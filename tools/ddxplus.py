#!/usr/bin/env python3
"""Turn DDXPlus test patients into sumo-ddx case files. Research use only.

DDXPlus (Fansi Tchango et al., 2022; CC BY) is a set of synthetic patients
over 49 conditions. This maps each condition to a SUMO condition through its
ICD-10 code and SUMO's codeMapping facts, and writes a deterministic sample
of the test split as case files whose presentation is the English text of
each evidence the patient has: the question, and for a categorical or
multi-choice evidence the chosen value. `ddx-eval` then reads them with the
same lexical extraction as the published case reports.

A patient whose evidence text names the diagnosis is left out, as a case
report whose presentation names it would be. Standard library only.

  python3 tools/ddxplus.py --sumo ../sumo --sources build/sources/ddxplus \
      --per-condition 10 --out build/ddxplus
"""

import argparse
import ast
import collections
import csv
import datetime
import io
import json
import os
import sys
import unicodedata
import zipfile

sys.path.insert(0, os.path.dirname(__file__))
from import_hpo import Sumo  # noqa: E402

SOURCE_URL = "https://figshare.com/articles/dataset/DDXPlus_Dataset/20043374"
ATTRIBUTION = (
    "Fansi Tchango A, Goel R, Wen Z, Martel J, Ghosn J. DDXPlus: A New Dataset "
    "For Automatic Medical Diagnosis. NeurIPS Datasets and Benchmarks, 2022. "
    "Licensed under CC-BY-4.0. A test-split patient, written out as the English "
    "text of the evidence it has."
)


def codes_of(icd):
    """'j17, j18' -> ['J17', 'J18']; 'D64.9' -> ['D649']."""
    return [c.strip().upper().replace(".", "") for c in icd.split(",") if c.strip()]


def fold(name):
    """A name without accents, so that the ASCII override table matches it."""
    return "".join(c for c in unicodedata.normalize("NFKD", name) if not unicodedata.combining(c))


def load_overrides(path):
    """DDXPlus English name -> SUMO term, or None to reject."""
    out = {}
    if os.path.exists(path):
        for line in open(path, encoding="utf-8"):
            if line.startswith("#") or not line.strip():
                continue
            name, term = line.rstrip("\n").split("\t")[:2]
            out[fold(name)] = None if term == "-" else term
    return out


def map_conditions(conditions, sumo, overrides):
    """condition_name -> (SUMO term or None, codes, how).

    A condition maps by its exact ICD-10 code, or failing that by its English
    name matching a SUMO termFormat. The three-character category is not
    used: it maps epiglottitis (J05.1) to croup (J05) and anaphylaxis (T78.0)
    to an adverse drug effect (T78)."""
    out = {}
    for name, c in conditions.items():
        codes = codes_of(c["icd10-id"])
        english = fold(c["cond-name-eng"])
        if english in overrides:
            term = overrides[english]
            out[name] = (term, codes, "reviewed" if term else "reviewed: rejected")
            continue
        by_code = {t for code in codes for t in sumo.codes.get(code, ()) if sumo.kind(t) == "condition"}
        by_name = {t for t in sumo.names.get(c["cond-name-eng"].lower(), ()) if sumo.kind(t) == "condition"}
        if len(by_code) == 1:
            out[name] = (next(iter(by_code)), codes, "code")
        elif not by_code and len(by_name) == 1:
            out[name] = (next(iter(by_name)), codes, "name")
        else:
            found = ",".join(sorted(by_code | by_name))
            out[name] = (None, codes, f"review: {found}" if found else "no SUMO condition")
    return out


def evidence_text(token, evidences):
    """The English text of one EVIDENCES token, such as E_91 or E_54_@_V_112."""
    name, _, value = token.partition("_@_")
    e = evidences.get(name)
    if e is None:
        return None
    text = e["question_en"].strip()
    if value:
        meaning = e.get("value_meaning", {}).get(value, {})
        label = meaning.get("en") if isinstance(meaning, dict) else None
        if not label or label.upper() == "NA":
            return None
        text = f"{text} {label}."
    return text


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--sumo", required=True)
    ap.add_argument("--sources", default="build/sources/ddxplus")
    ap.add_argument("--per-condition", type=int, default=10)
    ap.add_argument("--out", default="build/ddxplus")
    ap.add_argument("--overrides", default=os.path.join(os.path.dirname(__file__), "ddxplus-sumo.tsv"))
    args = ap.parse_args()

    conditions = json.load(open(os.path.join(args.sources, "release_conditions.json"), encoding="utf-8"))
    evidences = json.load(open(os.path.join(args.sources, "release_evidences.json"), encoding="utf-8"))
    sumo = Sumo(args.sumo)
    mapping = map_conditions(conditions, sumo, load_overrides(args.overrides))

    os.makedirs(args.out, exist_ok=True)
    with open(os.path.join(args.out, "conditions.tsv"), "w", encoding="utf-8") as f:
        f.write("ddxplus\tenglish\ticd10\tsumo\tnote\n")
        for name in sorted(conditions):
            term, codes, note = mapping[name]
            f.write(f"{name}\t{conditions[name]['cond-name-eng']}\t{','.join(codes)}\t{term or '-'}\t{note}\n")

    cases_dir = os.path.join(args.out, "cases", "ddxplus")
    os.makedirs(cases_dir, exist_ok=True)
    today = datetime.date.today().isoformat()
    taken = collections.Counter()
    leaks = collections.Counter()
    zf = zipfile.ZipFile(os.path.join(args.sources, "release_test_patients.zip"))
    member = zf.namelist()[0]
    reader = csv.DictReader(io.TextIOWrapper(zf.open(member), encoding="utf-8"))
    by_any_name = {}
    for key, c in conditions.items():
        by_any_name[key] = key
        by_any_name[c["cond-name-eng"]] = key
    for i, row in enumerate(reader):
        name = by_any_name.get(row["PATHOLOGY"], row["PATHOLOGY"])
        term, codes, _ = mapping.get(name, (None, [], ""))
        if term is None or taken[name] >= args.per_condition:
            continue
        texts = []
        for token in ast.literal_eval(row["EVIDENCES"]):
            t = evidence_text(token, evidences)
            if t and t not in texts:
                texts.append(t)
        if not texts:
            continue
        sex = {"F": "female", "M": "male"}.get(row["SEX"], "")
        opening = f"A {row['AGE']}-year-old {sex} patient.".replace("  ", " ")
        presentation = [opening, " ".join(texts)]
        stated = conditions[name]["cond-name-eng"]
        text = " ".join(presentation).lower()
        if stated.lower() in text or name.lower() in text:
            leaks[name] += 1
            continue
        case = {
            "schema_version": 1,
            "id": f"synthetic:ddxplus-test-{i}",
            "source": {
                "kind": "synthetic",
                "url": SOURCE_URL,
                "title": f"DDXPlus test patient {i}",
                "authors": ["Fansi Tchango A", "Goel R", "Wen Z", "Martel J", "Ghosn J"],
                "year": 2022,
            },
            "license": {
                "spdx": "CC-BY-4.0",
                "url": "https://creativecommons.org/licenses/by/4.0/",
                "attribution": ATTRIBUTION,
            },
            "retrieved": today,
            "presentation": presentation,
            "final_diagnosis": {
                "sumo": [term],
                "icd10": codes,
                "stated": stated,
                "basis": "ddxplus",
                "reviewed": False,
            },
            "notes": [f"DDXPlus differential: {row['DIFFERENTIAL_DIAGNOSIS'][:400]}"],
        }
        with open(os.path.join(cases_dir, f"ddxplus-test-{i}.json"), "w", encoding="utf-8") as f:
            json.dump(case, f, indent=2, ensure_ascii=True)
            f.write("\n")
        taken[name] += 1

    mapped = sum(1 for t, _, _ in mapping.values() if t)
    print(f"{mapped} of {len(conditions)} DDXPlus conditions map to SUMO; "
          f"{sum(taken.values())} cases written; {sum(leaks.values())} left out for naming the diagnosis")


if __name__ == "__main__":
    main()
