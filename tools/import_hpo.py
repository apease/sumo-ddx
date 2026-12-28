#!/usr/bin/env python3
"""Turn HPO disease annotations into SUMO findings facts. Research use only.

Reads the Orphanet-sourced rows of HPO's phenotype.hpoa, maps each Orphanet
disease to SUMO through MONDO's exact (equivalentTo) Orphanet and ICD-10-CM
cross-references and SUMO's own codeMapping facts, and maps each HPO finding
to a SUMO finding term by English name, falling back to the nearest HPO
ancestor that has one. It writes:

  - a KIF file of diseaseSymptomFrequency facts (for findings that are SUMO
    conditions) and pathologicSymptom facts (for findings that are SUMO
    process classes), each with a comment naming its Orphanet disease and
    HPO term, and a header with the HPO, MONDO and SUMO versions;
  - review lists: HPO findings with no SUMO term, and Orphanet diseases that
    map to no SUMO term or to more than one.

Only the Orphanet rows are used: OMIM-sourced annotations carry OMIM's own
terms of use. Standard library only.

  python3 tools/import_hpo.py --sumo ../sumo --sources build/sources \
      --chapters AB --out build/hpo
"""

import argparse
import collections
import glob
import os
import re
import subprocess

# HPO frequency terms -> SUMO FindingFrequencyAttribute instances.
BANDS = {
    "HP:0040280": "ObligateFinding",
    "HP:0040281": "VeryFrequentFinding",
    "HP:0040282": "FrequentFinding",
    "HP:0040283": "OccasionalFinding",
    "HP:0040284": "VeryRareFinding",
    "HP:0040285": "ExcludedFinding",
}
BAND_ORDER = list(BANDS.values())

# The phenotypic abnormality root; ancestors at or above it are too general
# to stand for a finding.
HPO_ROOTS = {"HP:0000118", "HP:0000001"}

# How far up the HPO hierarchy a finding may be generalized.
MAX_ANCESTOR_STEPS = 2

FINDING_ROOTS_CONDITION = "DiseaseOrSyndrome"

# Bands strong enough to state a process finding, which has no frequency
# relation of its own: a process stated as a symptom reads as a common one.
PROCESS_BANDS = {None, "ObligateFinding", "VeryFrequentFinding", "FrequentFinding"}


def without_article(name):
    """A termFormat without a leading article: "a fever" -> "fever"."""
    for a in ("a ", "an ", "the "):
        if name.startswith(a):
            return name[len(a):]
    return name


def parse_obo(path):
    """id -> {name, exact synonyms, is_a parents, equivalentTo xrefs}."""
    terms, cur = {}, None
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line == "[Term]":
            cur = {"name": None, "syn": [], "is_a": [], "eq": [], "obsolete": False}
            continue
        if line.startswith("["):
            cur = None
            continue
        if cur is None:
            continue
        if line.startswith("id: "):
            terms[line[4:].strip()] = cur
        elif line.startswith("name: "):
            cur["name"] = line[6:].strip()
        elif line.startswith('synonym: "'):
            m = re.match(r'synonym: "(.*?)" EXACT', line)
            if m:
                cur["syn"].append(m.group(1))
        elif line.startswith("is_a: "):
            cur["is_a"].append(line.split()[1])
        elif line.startswith("xref: ") and "MONDO:equivalentTo" in line:
            cur["eq"].append(line.split()[1])
        elif line.startswith("is_obsolete: true"):
            cur["obsolete"] = True
    return terms


def obo_version(path):
    for line in open(path, encoding="utf-8"):
        if line.startswith("data-version: "):
            return line.split(": ", 1)[1].strip()
        if line.startswith("[Term]"):
            break
    return "unknown"


class Sumo:
    """The few SUMO facts the import needs, read with regular expressions."""

    def __init__(self, sumo_dir):
        text = "".join(
            open(f, encoding="utf-8", errors="replace").read()
            for f in sorted(glob.glob(os.path.join(sumo_dir, "*.kif")))
        )
        self.codes = collections.defaultdict(set)
        # Codes are written with or without the dot (K29.0, K290); compare
        # them without it, as MONDO's are.
        for m in re.finditer(r'\(codeMapping ICD10CM "([A-Z][0-9A-Z.]*)" (\w+)\)', text):
            self.codes[m.group(1).replace(".", "")].add(m.group(2))
        self.names = collections.defaultdict(set)
        for m in re.finditer(
            r'\(termFormat English(?:Written)?Language (\w+) "([^"]+)"\)', text
        ):
            self.names[without_article(m.group(2).lower())].add(m.group(1))
        self.instance = collections.defaultdict(set)
        for m in re.finditer(r"\(instance (\w+) (\w+)\)", text):
            self.instance[m.group(1)].add(m.group(2))
        self.up = collections.defaultdict(set)
        for m in re.finditer(r"\((?:subclass|subAttribute) (\w+) (\w+)\)", text):
            self.up[m.group(1)].add(m.group(2))
        self.revision = git_revision(sumo_dir)

    def closure(self, term):
        seen, stack = set(), [term]
        while stack:
            t = stack.pop()
            for p in self.up.get(t, ()):
                if p not in seen:
                    seen.add(p)
                    stack.append(p)
        return seen

    def kind(self, term):
        """'condition', 'pathologic' or 'process' (a BiologicalProcess that is
        not pathologic), or None, for a candidate finding term."""
        tops = {term} | self.closure(term)
        classes = {c for t in tops for c in self.instance.get(t, ())}
        if any(FINDING_ROOTS_CONDITION in {c} | self.closure(c) for c in classes):
            return "condition"
        if "PathologicProcess" in tops:
            return "pathologic"
        if "BiologicalProcess" in tops:
            return "process"
        return None


def git_revision(path):
    try:
        out = subprocess.run(
            ["git", "-C", path, "rev-parse", "HEAD"],
            capture_output=True, text=True, check=True,
        )
        return out.stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def load_overrides(path):
    """HPO id -> SUMO term, or None where a name match is wrong."""
    out = {}
    if not os.path.exists(path):
        return out
    for line in open(path, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        hp_id, term = line.rstrip("\n").split("\t")[:2]
        out[hp_id] = None if term == "-" else term
    return out


def finding_term(hp_id, hpo, sumo, overrides):
    """(SUMO term, kind, HPO term it was matched at, steps up) or None."""
    frontier, seen = [hp_id], set()
    for steps in range(MAX_ANCESTOR_STEPS + 1):
        for field in ("name", "syn"):
            found = []
            for h in frontier:
                e = hpo.get(h)
                if not e or h in HPO_ROOTS:
                    continue
                labels = [e["name"] or ""] if field == "name" else e["syn"]
                for name in labels:
                    for t in sorted(sumo.names.get(without_article(name.lower()), ())):
                        k = sumo.kind(t)
                        if k:
                            found.append((t, k, h, steps))
            for h in frontier:
                if h in overrides and field == "name":
                    t = overrides[h]
                    if t is None:
                        continue
                    found.insert(0, (t, sumo.kind(t), h, steps))
                    return found[0]
            found = [f for f in found if f[2] not in overrides]
            if found:
                terms = {f[0] for f in found}
                return found[0] if len(terms) == 1 else ("AMBIGUOUS", None, frontier[0], steps)
        seen.update(frontier)
        frontier = [
            p for h in frontier for p in hpo.get(h, {}).get("is_a", ()) if p not in seen
        ]
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--sumo", required=True)
    ap.add_argument("--sources", default="build/sources")
    ap.add_argument("--chapters", default="AB", help="ICD-10 chapter letters")
    ap.add_argument("--out", default="build/hpo")
    ap.add_argument("--overrides", default=os.path.join(os.path.dirname(__file__), "hpo-sumo.tsv"),
                    help="reviewed HPO -> SUMO term table; '-' rejects a name match")
    args = ap.parse_args()

    src = args.sources
    hpo = parse_obo(os.path.join(src, "hp.obo"))
    mondo = parse_obo(os.path.join(src, "mondo.obo"))
    sumo = Sumo(args.sumo)
    overrides = load_overrides(args.overrides)
    hpoa = os.path.join(src, "phenotype.hpoa")
    hpoa_version = "unknown"
    with open(hpoa, encoding="utf-8") as f:
        for line in f:
            if line.startswith("#version: "):
                hpoa_version = line.split(": ", 1)[1].strip()
                break

    orpha_icd = collections.defaultdict(set)
    for m in mondo.values():
        orphas = [x.split(":")[1] for x in m["eq"] if x.startswith("Orphanet:")]
        icds = {x.split(":")[1].replace(".", "") for x in m["eq"] if x.startswith("ICD10CM:")}
        for o in orphas:
            orpha_icd[o] |= icds

    rows = collections.defaultdict(list)
    names = {}
    with open(hpoa, encoding="utf-8") as f:
        for line in f:
            if not line.startswith("ORPHA:"):
                continue
            c = line.rstrip("\n").split("\t")
            if c[10] != "P":
                continue
            o = c[0].split(":")[1]
            names[o] = c[1]
            rows[o].append(c)

    disease_review, disease_sumo = [], {}
    for o in sorted(rows, key=int):
        codes = sorted(c for c in orpha_icd.get(o, ()) if c[0] in args.chapters)
        if not codes:
            continue
        terms = set()
        for code in codes:
            exact = sumo.codes.get(code)
            terms |= exact if exact else sumo.codes.get(code[:3], set())
        if len(terms) == 1 and sumo.kind(next(iter(terms))) == "condition":
            disease_sumo[o] = (terms.pop(), codes)
        elif len(terms) == 1:
            t = terms.pop()
            disease_review.append((o, names[o], ",".join(codes), t + " (not a DiseaseOrSyndrome instance)"))
        else:
            disease_review.append((o, names[o], ",".join(codes), ",".join(sorted(terms)) or "-"))

    by_sumo = collections.defaultdict(list)
    for o, (t, _) in disease_sumo.items():
        by_sumo[t].append(o)
    for t, os_ in by_sumo.items():
        if len(os_) > 1:
            for o in os_:
                disease_review.append((o, names[o], ",".join(disease_sumo[o][1]), t + " (shared)"))
                del disease_sumo[o]

    facts = {}
    unmapped = collections.defaultdict(set)
    mapped = collections.defaultdict(set)
    negated = []
    for o, (disease, codes) in sorted(disease_sumo.items(), key=lambda x: x[1][0]):
        for c in rows[o]:
            hp_id, qualifier, freq = c[3], c[2], c[7]
            if qualifier == "NOT":
                # An Orphanet NOT row may record a finding looked for and not
                # found, which is weaker than ExcludedFinding's universal.
                negated.append((o, disease, hp_id, hpo.get(hp_id, {}).get("name")))
                continue
            band = BANDS.get(freq)
            match = finding_term(hp_id, hpo, sumo, overrides)
            if not match or match[0] == "AMBIGUOUS":
                unmapped[hp_id].add(disease)
                continue
            term, kind, at, steps = match
            mapped[(at, term)].add(disease)
            if term == disease:
                continue
            if steps and band == "ExcludedFinding":
                # Lacking a specific finding says nothing about its ancestor.
                continue
            key = (disease, term)
            prev = facts.get(key)
            note = f"ORPHA:{o} {hp_id} {hpo[hp_id]['name']}" + (
                f" (as {at} {hpo[at]['name']})" if steps else ""
            )
            if prev is None:
                facts[key] = {"kind": kind, "band": band, "notes": [note]}
            else:
                prev["notes"].append(note)
                if band and band != "ExcludedFinding":
                    if prev["band"] in (None, "ExcludedFinding") or BAND_ORDER.index(band) < BAND_ORDER.index(prev["band"]):
                        prev["band"] = band

    os.makedirs(args.out, exist_ok=True)
    kif_path = os.path.join(args.out, "HPOFindings.kif")
    with open(kif_path, "w", encoding="ascii", errors="replace") as out:
        out.write(header(hpoa_version, obo_version(os.path.join(src, "hp.obo")),
                         obo_version(os.path.join(src, "mondo.obo")), sumo.revision,
                         args.chapters))
        current = None
        for (disease, term), f in sorted(facts.items()):
            if disease != current:
                out.write(f"\n;; {disease}\n")
                current = disease
            for n in f["notes"]:
                out.write(f";;   {ascii_only(n)}\n")
            if f["kind"] == "condition" and f["band"]:
                out.write(f"(diseaseSymptomFrequency {disease} {term} {f['band']})\n")
            elif f["kind"] == "condition":
                out.write(f"(diseaseSymptom {disease} {term})\n")
            elif f["band"] in PROCESS_BANDS:
                relation = "pathologicSymptom" if f["kind"] == "pathologic" else "processSymptom"
                out.write(f"({relation} {disease} {term})\n")
            else:
                out.write(f";;   not stated: a process finding in band {f['band']}\n")

    with open(os.path.join(args.out, "unmapped-findings.tsv"), "w", encoding="utf-8") as out:
        out.write("diseases\thpo_id\tname\tsumo_diseases\n")
        for h, ds in sorted(unmapped.items(), key=lambda x: (-len(x[1]), x[0])):
            out.write(f"{len(ds)}\t{h}\t{hpo.get(h, {}).get('name')}\t{','.join(sorted(ds))}\n")
    with open(os.path.join(args.out, "mapped-findings.tsv"), "w", encoding="utf-8") as out:
        out.write("diseases\thpo_id\tname\tsumo\tkind\n")
        for (h, t), ds in sorted(mapped.items(), key=lambda x: (-len(x[1]), x[0])):
            out.write(f"{len(ds)}\t{h}\t{hpo[h]['name']}\t{t}\t{sumo.kind(t)}\n")
    with open(os.path.join(args.out, "negated-review.tsv"), "w", encoding="utf-8") as out:
        out.write("orpha\tsumo\thpo_id\tname\n")
        for r in negated:
            out.write("\t".join(str(x) for x in r) + "\n")
    with open(os.path.join(args.out, "disease-review.tsv"), "w", encoding="utf-8") as out:
        out.write("orpha\tname\ticd10cm\tsumo\n")
        for r in sorted(disease_review, key=lambda r: int(r[0])):
            out.write("\t".join(r) + "\n")

    by_kind = collections.Counter(
        ("frequency" if f["kind"] == "condition" and f["band"] else
         f["kind"] if f["kind"] == "condition" or f["band"] in PROCESS_BANDS else "dropped")
        for f in facts.values()
    )
    print(f"{len(disease_sumo)} Orphanet diseases mapped to {len(set(d for d, _ in facts))} SUMO conditions; "
          f"{len(disease_review)} for review; {len(negated)} NOT rows held for review")
    print(f"{len(facts)} facts: {dict(by_kind)}; {len(unmapped)} HPO findings unmapped")
    print(f"wrote {kif_path}")


def ascii_only(s):
    return s.encode("ascii", "replace").decode("ascii")


def header(hpoa, hp, mondo, sumo_rev, chapters):
    return f""";; ===========================================================================
;; HPOFindings.kif
;;
;; Findings of the conditions of ICD-10-CM chapters {', '.join(chapters)}, and how
;; often each goes with its condition, from the Human Phenotype Ontology
;; disease annotations contributed by Orphanet.  Each fact restates one
;; annotation with &%diseaseSymptomFrequency, or, for a finding that SUMO
;; states as a process, with &%pathologicSymptom or &%processSymptom; the
;; comment above it names the Orphanet disease and the HPO term.  A finding
;; with no SUMO term of its own is stated with the nearest HPO ancestor that
;; has one, which the comment records.  A process finding in a band below 30
;; percent is not stated, because those relations carry no band.
;;
;; This service/product uses the Human Phenotype Ontology (version {hpoa}).
;; Find out more at http://www.human-phenotype-ontology.org
;;
;; Sources: phenotype.hpoa {hpoa}, hp.obo {hp}, MONDO {mondo} (CC BY 4.0) for
;; the Orphanet to ICD-10-CM correspondence, and SUMO {sumo_rev[:12]} for the
;; ICD-10-CM codes of its conditions.  The HPO files are not reproduced or
;; altered.  Generated by tools/import_hpo.py in sumo-ddx; regenerate it
;; rather than editing it.
;;
;; This information is provided for general educational and informational
;; purposes only and does not constitute medical advice, diagnosis, or
;; treatment. It is not a substitute for professional clinical judgment or an
;; evaluation by a qualified healthcare provider who knows your medical
;; history. Always seek the advice of a physician or other qualified health
;; professional with any questions about a medical condition, and never
;; disregard or delay seeking professional care because of something you have
;; read here.
;;
;; Access to and use of these products is governed by the GNU General Public
;; License <http://www.gnu.org/copyleft/gpl.html>.  By using these products,
;; you agree to be bound by the terms of the GPL.
;;
;; Author: Adam Pease
;;
;; We ask that people using or referencing this work cite our primary paper
;; and book:
;;
;; Niles, I., and Pease, A.  2001.  Towards a Standard Upper Ontology.  In
;; Proceedings of the 2nd International Conference on Formal Ontology in
;; Information Systems (FOIS-2001), Chris Welty and Barry Smith, eds,
;; Ogunquit, Maine, October 17-19, 2001.  See also http://www.ontologyportal.org
;;
;; Pease, A., (2011). Ontology: A Practical Guide. Articulate Software Press,
;; Angwin, CA. ISBN 978-1-889455-10-5.
;;
;; Written with the help of a Frontier model LLM.
;; ===========================================================================
"""


if __name__ == "__main__":
    main()
