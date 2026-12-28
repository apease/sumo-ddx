#!/usr/bin/env python3
"""Collect open-access case reports from PubMed Central for SUMO conditions.

For each condition that SUMO maps to the chosen ICD-10 chapters, search
PubMed for English case reports in the PMC open-access subset whose title
names the condition, fetch the JATS full text from PMC, keep only articles
whose licence allows the text and an adaptation of it to be published, and
write one case file per article (format: schema/case.schema.json).

The case section is split at the first sentence that names the diagnosis,
one of its MeSH major topics, or its pathogen: the text before it is the
presentation, the rest is the reveal. Articles whose case section never
names the diagnosis, or names it first, are left out. Every case is written
with reviewed=false.

Uses only the standard library. NCBI asks for at most three requests a
second without an API key; this script waits between requests.
"""

import argparse
import datetime
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

EUTILS = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/"
TOOL = "sumo-ddx"
DELAY = 0.4

CASE_SECTION = re.compile(
    r"^\s*(\d+\.?\s*)?(case\s*(\d+\s*)?(presentation|report|description|summary|history|details)?"
    r"|patient\s*(presentation|information|history)?|clinical\s*(presentation|case|summary|history))\s*:?\s*$",
    re.I,
)
UNRELIABLE_TITLE = re.compile(
    r"mimic|masquerad|misdiagnos|mistaken|simulat|pseudo|-like|disguised|imitat|"
    r"\bvs\.?\b|\bversus\b|rule out|ruled out|dilemma",
    re.I,
)
LICENSE_URL = re.compile(r"creativecommons\.org/licenses/(by(?:-nc)?(?:-sa|-nd)?)/(\d\.\d)", re.I)
CC0_URL = re.compile(r"creativecommons\.org/publicdomain/zero/1\.0", re.I)
SKIP_TAGS = {"fig", "table-wrap", "disp-formula", "supplementary-material", "label"}


def get(url, params):
    params = dict(params, tool=TOOL)
    full = url + "?" + urllib.parse.urlencode(params)
    for attempt in range(4):
        time.sleep(DELAY * (attempt + 1))
        try:
            with urllib.request.urlopen(full, timeout=60) as resp:
                return resp.read()
        except OSError as err:
            last = err
    raise RuntimeError(f"{full}: {last}")


def read_sumo(sumo_dir, chapters):
    """Return {term: {"icd10": [...], "names": [...], "pathogens": [...]}}."""
    texts = []
    for name in sorted(os.listdir(sumo_dir)):
        if name.endswith(".kif"):
            with open(os.path.join(sumo_dir, name), encoding="utf-8", errors="replace") as f:
                texts.append(f.read())
    kif = "\n".join(texts)
    terms = {}
    for code, term in re.findall(r'^\(codeMapping ICD10CM "([A-Z][0-9A-Z.]*)" (\w+)\)', kif, re.M):
        if code[0] in chapters:
            terms.setdefault(term, {"icd10": [], "names": [], "pathogens": []})["icd10"].append(code)
    formats = {}
    for term, text in re.findall(r'^\(termFormat EnglishWrittenLanguage (\w+) "([^"]+)"\)', kif, re.M):
        formats.setdefault(term, []).append(text)
    pathogens = {}
    for disease, pathogen in re.findall(r"^\(diseasePathogen (\w+) (\w+)\)", kif, re.M):
        pathogens.setdefault(disease, []).append(pathogen)
    for term, entry in terms.items():
        entry["names"] = sorted({n.lower() for n in formats.get(term, []) if len(n) >= 4})
        names = {n.lower() for p in pathogens.get(term, []) for n in formats.get(p, []) if len(n) >= 4}
        genera = {n.split()[0] for n in names if " " in n and len(n.split()[0]) >= 6}
        entry["pathogens"] = sorted(names | genera)
    # A codeMapping may name a class (an inflammation, a bacterium), which no
    # patient can have as a diagnosis.
    sys.path.insert(0, os.path.dirname(__file__))
    from import_hpo import Sumo
    sumo = Sumo(sumo_dir)
    return {t: e for t, e in terms.items() if e["names"] and sumo.kind(t) == "condition"}


def mesh_variants(heading):
    """`Malaria, Falciparum` -> `malaria, falciparum` and `falciparum malaria`."""
    h = heading.lower()
    out = {h}
    if ", " in h:
        head, mod = h.split(", ", 1)
        out.add(f"{mod} {head}")
    return out


def mentions(text, names):
    """The first name found in text. A name may be followed by more letters,
    so `vibrio cholera` matches `vibrio cholerae`; a name of seven letters or
    more may also end a longer word, so `tuberculosis` matches
    `antituberculosis`."""
    low = text.lower()
    for n in names:
        lead = "" if len(n) >= 7 else r"(?<![a-z])"
        if re.search(lead + re.escape(n), low):
            return n
    return None


SENTENCE_END = re.compile(r"(?<=[.!?])\s+(?=[A-Z(])")


def split_case(paras, names):
    """Split at the first sentence naming the diagnosis.

    Returns (presentation, reveal, stated), or None when no paragraph names
    it or nothing precedes the first mention."""
    for idx, p in enumerate(paras):
        if not mentions(p, names):
            continue
        sentences = SENTENCE_END.split(p)
        for j, sent in enumerate(sentences):
            stated = mentions(sent, names)
            if stated:
                head = " ".join(sentences[:j]).strip()
                tail = " ".join(sentences[j:]).strip()
                presentation = paras[:idx] + ([head] if head else [])
                if not presentation:
                    return None
                return presentation, [tail] + paras[idx + 1:], stated
        # The name spans a sentence break; split at the paragraph.
        if idx == 0:
            return None
        return paras[:idx], paras[idx:], mentions(p, names)
    return None


def search(term_name, retmax):
    query = (
        f'"{term_name}"[ti] AND "Case Reports"[pt] AND "pubmed pmc open access"[filter]'
        " AND english[la]"
    )
    data = json.loads(get(EUTILS + "esearch.fcgi", {
        "db": "pubmed", "retmode": "json", "retmax": retmax, "sort": "relevance", "term": query,
    }))
    return data["esearchresult"]["idlist"]


def fetch_pubmed(pmids):
    root = ET.fromstring(get(EUTILS + "efetch.fcgi", {"db": "pubmed", "retmode": "xml", "id": ",".join(pmids)}))
    out = {}
    for art in root.iter("PubmedArticle"):
        pmid = art.findtext(".//MedlineCitation/PMID")
        ids = {i.get("IdType"): (i.text or "") for i in art.iterfind(".//PubmedData/ArticleIdList/ArticleId")}
        authors = []
        for a in art.iterfind(".//AuthorList/Author"):
            last, init = a.findtext("LastName"), a.findtext("Initials")
            if last:
                authors.append(f"{last} {init or ''}".strip())
            elif a.findtext("CollectiveName"):
                authors.append(a.findtext("CollectiveName"))
        year = art.findtext(".//JournalIssue/PubDate/Year") or (art.findtext(".//JournalIssue/PubDate/MedlineDate") or "")[:4]
        out[pmid] = {
            "title": "".join(art.find(".//ArticleTitle").itertext()).strip(),
            "journal": art.findtext(".//Journal/Title"),
            "year": int(year) if year.isdigit() else None,
            "authors": authors,
            "pmcid": ids.get("pmc"),
            "doi": ids.get("doi"),
            "mesh_major": major_topics(art),
            "types": [p.text for p in art.iterfind(".//PublicationTypeList/PublicationType")],
        }
    return out


def major_topics(art):
    out = []
    for mh in art.iterfind(".//MeshHeadingList/MeshHeading"):
        d = mh.find("DescriptorName")
        if d is None:
            continue
        if d.get("MajorTopicYN") == "Y" or any(q.get("MajorTopicYN") == "Y" for q in mh.iterfind("QualifierName")):
            out.append(d.text)
    return out


def license_of(article):
    for el in article.iter():
        tag = el.tag.split("}")[-1]
        if tag == "license_ref" and el.text:
            url = el.text.strip()
            break
    else:
        url = None
        for el in article.iter("license"):
            for k, v in el.attrib.items():
                if k.endswith("href"):
                    url = v
    if not url:
        return None, None
    if CC0_URL.search(url):
        return "CC0-1.0", url
    m = LICENSE_URL.search(url)
    if not m:
        return None, url
    return f"CC-{m.group(1).upper()}-{m.group(2)}", url


def text_of(el):
    parts = []
    def walk(node):
        tag = node.tag.split("}")[-1]
        if tag in SKIP_TAGS or (tag == "xref" and node.get("ref-type") == "bibr"):
            if node.tail:
                parts.append(node.tail)
            return
        if node.text:
            parts.append(node.text)
        for child in node:
            walk(child)
        if node.tail:
            parts.append(node.tail)
    walk(el)
    text = "".join(parts)
    text = re.sub(r"\[\s*[,\u2013\-\s]*\]|\(\s*[,\u2013\-\s]*\)", "", text)
    return re.sub(r"\s+", " ", text).strip()


def paragraphs(node):
    """The <p> elements under node, outside figures and tables."""
    for child in node:
        tag = child.tag.split("}")[-1]
        if tag == "p":
            yield child
        elif tag not in SKIP_TAGS:
            yield from paragraphs(child)


def case_paragraphs(article):
    body = article.find("body")
    if body is None:
        return None
    for sec in body.iter("sec"):
        title = sec.findtext("title") or ""
        if CASE_SECTION.match(title):
            paras = [t for t in (text_of(p) for p in paragraphs(sec)) if t]
            return paras or None
    return None


def attribution(meta, spdx):
    authors = meta["authors"]
    who = ", ".join(authors[:3]) + (" et al." if len(authors) > 3 else "")
    parts = [who, meta["title"], meta["journal"] or "", str(meta["year"] or "")]
    line = ". ".join(p.rstrip(".") for p in parts if p) + "."
    if meta.get("doi"):
        line += f" doi:{meta['doi']}."
    return line + f" Licensed under {spdx}. Text extracted from the case section; citations and figures removed."


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--sumo", required=True, help="directory of SUMO .kif files")
    ap.add_argument("--out", required=True, help="output directory, e.g. corpus/pmc")
    ap.add_argument("--chapters", default="AB", help="ICD-10 chapter letters")
    ap.add_argument("--target", type=int, default=200)
    ap.add_argument("--per-term", type=int, default=3)
    ap.add_argument("--search-depth", type=int, default=12)
    args = ap.parse_args()

    os.makedirs(args.out, exist_ok=True)
    today = datetime.date.today().isoformat()
    terms = read_sumo(args.sumo, set(args.chapters))
    print(f"{len(terms)} SUMO conditions in chapters {args.chapters}", file=sys.stderr)

    seen, kept, rejected = set(), [], []
    for term in sorted(terms, key=lambda t: min(terms[t]["icd10"])):
        if len(kept) >= args.target:
            break
        entry = terms[term]
        pmids = []
        for name in entry["names"]:
            pmids += [p for p in search(name, args.search_depth) if p not in seen and p not in pmids]
        if not pmids:
            continue
        seen.update(pmids)
        metas = fetch_pubmed(pmids)
        candidates = []
        for pmid in pmids:
            meta = metas.get(pmid)
            if not meta:
                continue
            if "Case Reports" not in meta["types"]:
                rejected.append((pmid, term, "not a case report"))
            elif UNRELIABLE_TITLE.search(meta["title"]):
                rejected.append((pmid, term, "title suggests a differential, not a final diagnosis"))
            elif not meta["pmcid"]:
                rejected.append((pmid, term, "no PMC id"))
            elif not mentions(meta["title"], entry["names"]):
                rejected.append((pmid, term, "title does not name the condition"))
            else:
                candidates.append((pmid, meta))
        took = 0
        for i in range(0, len(candidates), 20):
            if took >= args.per_term or len(kept) >= args.target:
                break
            batch = candidates[i:i + 20]
            root = ET.fromstring(get(EUTILS + "efetch.fcgi", {
                "db": "pmc", "id": ",".join(m["pmcid"].removeprefix("PMC") for _, m in batch),
            }))
            by_pmcid = {}
            for art in root.iter("article"):
                for aid in art.iterfind(".//article-meta/article-id"):
                    if aid.get("pub-id-type") in ("pmc", "pmcid"):
                        by_pmcid["PMC" + (aid.text or "").removeprefix("PMC")] = art
            for pmid, meta in batch:
                if took >= args.per_term or len(kept) >= args.target:
                    break
                art = by_pmcid.get(meta["pmcid"])
                if art is None:
                    rejected.append((pmid, term, "PMC full text not returned"))
                    continue
                if art.get("article-type") != "case-report":
                    rejected.append((pmid, term, f"article-type {art.get('article-type')}"))
                    continue
                spdx, lic_url = license_of(art)
                if spdx is None or "-ND-" in spdx:
                    rejected.append((pmid, term, f"licence not publishable: {spdx or lic_url or 'none'}"))
                    continue
                paras = case_paragraphs(art)
                if not paras:
                    rejected.append((pmid, term, "no case section"))
                    continue
                reveal_names = set(entry["names"]) | set(entry["pathogens"])
                for h in meta["mesh_major"]:
                    reveal_names |= mesh_variants(h)
                reveal_names = sorted(reveal_names, key=len, reverse=True)
                split = split_case(paras, reveal_names)
                if split is None:
                    rejected.append((pmid, term, "case section cannot be split before the diagnosis"))
                    continue
                presentation, reveal, stated = split
                case = {
                    "schema_version": 1,
                    "id": f"pmc:{meta['pmcid']}",
                    "source": {
                        "kind": "pmc",
                        "url": f"https://pmc.ncbi.nlm.nih.gov/articles/{meta['pmcid']}/",
                        "title": meta["title"],
                        "authors": meta["authors"],
                        "journal": meta["journal"],
                        "year": meta["year"],
                        "doi": meta["doi"],
                        "pmid": pmid,
                        "pmcid": meta["pmcid"],
                    },
                    "license": {"spdx": spdx, "url": lic_url, "attribution": attribution(meta, spdx)},
                    "retrieved": today,
                    "presentation": presentation,
                    "reveal": reveal,
                    "final_diagnosis": {
                        "sumo": [term],
                        "icd10": sorted(entry["icd10"]),
                        "stated": stated,
                        "mesh_major": meta["mesh_major"],
                        "basis": "title+mesh",
                        "reviewed": False,
                    },
                    "findings": [],
                    "notes": [],
                }
                with open(os.path.join(args.out, f"{meta['pmcid']}.json"), "w", encoding="utf-8") as f:
                    json.dump(case, f, ensure_ascii=False, indent=2)
                    f.write("\n")
                kept.append((meta["pmcid"], pmid, term, spdx, meta["title"]))
                took += 1
        print(f"{term}: {took} kept, {len(kept)} total", file=sys.stderr)

    with open(os.path.join(args.out, "index.tsv"), "w", encoding="utf-8") as f:
        f.write("pmcid\tpmid\tsumo\tlicense\ttitle\n")
        for row in sorted(kept):
            f.write("\t".join(row) + "\n")
    with open(os.path.join(args.out, "rejected.tsv"), "w", encoding="utf-8") as f:
        f.write("pmid\tsumo\treason\n")
        for row in rejected:
            f.write("\t".join(row) + "\n")
    print(f"kept {len(kept)}, rejected {len(rejected)}", file=sys.stderr)


if __name__ == "__main__":
    main()
