# Evaluation corpus

> **Research use only.** These are published case reports, collected to
> evaluate a research program. They are not clinical guidance.

Each `*.json` file is one case in the format of `schema/case.schema.json`.

## Licences

The case files are **not** under the repository's GPL-3.0 licence. Each file
keeps its source's licence in its `license` field, with the attribution that
licence requires. A case is included only if its licence allows both the
text and an adaptation of it (our encoding) to be published:

| Allowed | Excluded |
|---|---|
| US government works, CC0, CC BY, CC BY-SA, CC BY-NC, CC BY-NC-SA | any NoDerivatives (ND) licence, any other or unclear licence |

Text marked CC BY-NC or CC BY-NC-SA may not be used commercially and is
never merged into SUMO. Text taken from the sources has been shortened to
the case section, with citations and figures removed; nothing else in it
has been changed.

## Files

| Directory | Source |
|---|---|
| `pmc/` | PubMed Central open-access case reports, collected by `tools/collect_pmc.py`. `index.tsv` lists the cases kept; `rejected.tsv` lists the articles examined and why each was left out |
| `ddxplus/` | Synthetic patients from the test split of DDXPlus (Fansi Tchango et al., 2022, CC BY 4.0), ten per condition that maps to SUMO, written by `tools/ddxplus.py`. The presentation states each evidence the patient has, in the third person (`tools/ddxplus-statements.tsv`: "She has a cough." for DDXPlus's question "Do you have a cough?"). `conditions.tsv` is the mapping of the 49 DDXPlus conditions to SUMO; a patient whose evidence text names the diagnosis is left out |
| `synthetic/` | Our own reasoning-pitfall cases (anchoring, premature closure, framing, diagnostic momentum, psychiatric labelling, availability, search satisficing, representativeness, confirmation bias, triage cueing, a missed exposure history, a missed pulmonary embolism), CC BY 4.0. Each `notes` field names the pitfall and the findings that do not fit the first label |

## Case fields that matter for evaluation

- `presentation`: the case text before the first sentence that names the
  diagnosis, its MeSH major topic or its pathogen. This is all the encoder
  sees.
- `reveal`: the rest of the case section.
- `findings`: the presentation's findings encoded by hand in SUO-KIF, each
  with its source sentence; empty until the case is encoded. Every synthetic
  case and 285 PMC cases are encoded. The evaluator uses an encoding instead
  of reading the text whenever a case has one.
- `final_diagnosis.reviewed`: `false` until a person has checked the
  diagnosis and the split. Unreviewed cases are reported separately.
