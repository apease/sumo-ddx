# sumo-ddx: differential diagnosis over SUMO

> **Research use only.** This report describes a research program that
> studies how far a formal ontology and automated theorem proving can
> support diagnostic reasoning. It is not a medical device and gives no
> medical advice.
>
> This information is provided for general educational and informational
> purposes only and does not constitute medical advice, diagnosis, or
> treatment. It is not a substitute for professional clinical judgment or an
> evaluation by a qualified healthcare provider who knows your medical
> history. Always seek the advice of a physician or other qualified health
> professional with any questions about a medical condition, and never
> disregard or delay seeking professional care because of something you have
> read here.

Status as of 2026-12-28, phases 0 to 5 of the project plan. SUMO PR 803 is
merged. All figures are from the findings matrix built from SUMO master
`fb71001a` (2026-12-28): 936 conditions and 3,577 rows.

## Summary

sumo-ddx ranks the conditions SUMO knows against a case presentation and
explains every rank from the ontology's own facts. On 498 open-access case
reports from PubMed Central (ICD-10 chapters A to N), the final diagnosis is
first in 6% of cases, in the top five in 14% and in the top ten in 21%. The
diagnosis is never ranked in 215 cases (43%), almost always because SUMO
states no finding of that condition that the case text names.

The largest gains came from content, not from the scorer: reading the
`diseaseProcess` facts SUMO already had, and the 665 findings written for
chapters C to N, together took PMC top-5 from 10% to 14%. The main limit now
is reading the case text: the lexical extractor misses ordinary inflected
wording ("fainted", "swollen", "lost her appetite"), which is the step the
plan gives to nl2kif-rs.

## How it works

1. **Compile** (`ddx-compile`). SUMO's medical files are loaded with
   sigma-rs, and every fact relating a condition to a finding, site,
   pathogen or other feature becomes a row of a findings matrix, together
   with rows inherited through `subAttribute` and rows derived by rule. Every
   relation SUMO declares a `subrelation` of a known one is read too, so the
   296 `diseaseProcess` facts count as findings. A term is a condition only
   if SUMO makes it an instance of `DiseaseOrSyndrome`, directly, through a
   subclass, or through a `subAttribute` parent.
2. **Prove.** Each site and pathogen row is proved at the patient level
   with Vampire, from the hypothesis that a fresh constant is a human with
   the condition, and the proof is kept with the row. A row that also proves
   for an arbitrary human is marked trivial, and a control query (that the
   patient is a plant) must fail before any proof is trusted.
3. **Read the case.** The presentation is matched against the English names
   of matrix values, with negation cues ("denied", "no", "without") and
   "normal" cues ("lungs were clear"), which give no fact.
4. **Score** (`ddx-engine`). A naive-Bayes log-likelihood. A finding with an
   HPO frequency band weighs as the band's midpoint; a `diseaseProcess`
   finding as obligate; a finding with no band at 0.5, the expected value of
   an unknown frequency under a uniform prior. Every term is kept, so each
   score can be read back to the SUMO facts behind it.
5. **Next finding.** Over the five leading candidates, the unmentioned
   finding whose answer is expected to reduce uncertainty most.
6. **Medication check.** For the drugs a case names, SUMO's adverse
   effects that match a finding, contraindicated pairs, and pairs where one
   drug inhibits an enzyme that metabolizes the other. Reported beside the
   ranking, not scored.
7. **Research UI** (`ddx-server`). A local web page with the case form, the
   facts read, the ranked candidates with every term and the stored proofs,
   the next findings to check and the medication check, and a JSON API. It
   stores nothing it is sent.

## Content added to SUMO

| Content | Where | Size |
|---|---|---|
| `diseaseSymptomFrequency` and six HPO frequency bands, defined by `precision` on the proportion of patients and by `Likely`/`Unlikely` | `MedicalConditions.kif` (PR 803, merged) | 1 relation, 7 terms, tests MDC476-MDC483 |
| HPO annotations contributed by Orphanet, mapped through MONDO | `HPOFindings.kif` (PR 803) | 530 banded facts for 39 chapter A-B conditions |
| Five findings the annotations needed: thrombocytopenia, leukopenia, myalgia, photophobia, neck stiffness | `MedicalConditions.kif` (PR 803) | 5 terms |
| Six axioms with mis-scoped variables (bronchitis, and five "disease-free" axioms) | `Mid-level-ontology.kif` (PR 801, merged) | 6 axioms |
| Findings for 17 sparse chapter A-B conditions, and 665 findings for 115 chapter C-N conditions | `MedicalConditions.kif`, written by the Medicine ontology work | 754 facts |

## Corpora

| Corpus | Cases | Licence |
|---|---|---|
| PubMed Central open-access case reports, chapters A-B | 200 | CC BY, CC BY-SA, CC BY-NC, CC BY-NC-SA (per article) |
| PubMed Central open-access case reports, chapters C-N, 25 per chapter | 298 | as above |
| DDXPlus test patients, 10 per mapped condition | 279 | CC BY 4.0 |
| Synthetic reasoning-pitfall cases | 6 | CC BY 4.0, written for sumo-ddx |

A case report's presentation is the text before the first sentence that
names the diagnosis; a case whose presentation names it is left out.

## Results

Rank of the final diagnosis, all matrix rows; a candidate tied with the
diagnosis counts as ahead of it.

| Corpus | Top-1 | Top-5 | Top-10 | MRR |
|---|---|---|---|---|
| PMC, 498 cases | 6% | 14% | 21% | 0.102 |
| DDXPlus, 279 cases | 17% | 35% | 51% | 0.277 |

The PMC figures are the ones to read. DDXPlus patients are generated from a
symptom table, the way this engine reasons, so its figures flatter it.

### What the logic adds

The plan's baseline is the same scorer with only the facts SUMO states of
each condition, without inheritance or rules. On PMC:

| Rows used | Top-1 | Top-5 | Top-10 | MRR |
|---|---|---|---|---|
| Stated facts only | 6% | 14% | 20% | 0.105 |
| Stated, plus inherited rows the prover confirmed | 6% | 14% | 20% | 0.104 |
| Every row, inherited and by rule | 6% | 14% | 21% | 0.102 |

So far inheritance moves the PMC ranking by a case or two. On DDXPlus it
costs more: with stated facts only, the diagnosis is first in 19% of cases,
in the top five in 42% and in the top ten in 56% (MRR 0.304), against 17%,
35% and 51% with every row. The prover's main
contribution has been finding defects in SUMO (below). Of the 1,086 site
and pathogen rows asked, 975 proved for the condition. Of the
1,043 rows SUMO states, 75 were not proved in the time limit. Of the 43
inherited rows, 7 proved: 6 from the child condition's own axioms, and
`EndStageRenalDisease` through an inheritance rule written out by hand. The
other 36 are not entailed through inheritance at all (below): no time limit
would prove them. The research page and the evaluation report label them so.

### Progress on PMC top-5

| Step | Top-5 |
|---|---|
| Phase 2: first scorer, chapters A-B only | 10% |
| HPO bands, and `diseaseProcess` read through `subrelation` | 15% (A-B) |
| Chapters C-N added to the corpus, before their findings | 11% (all 498) |
| 665 findings for chapters C-N | 14% (all 498) |

### By ICD-10 chapter (PMC)

| Chapter | Cases | Top-5 | MRR | Never ranked |
|---|---|---|---|---|
| A | 179 | 12% | 0.075 | 25% |
| B | 21 | 10% | 0.034 | 43% |
| C | 25 | 16% | 0.135 | 60% |
| D | 25 | 12% | 0.054 | 64% |
| E | 25 | 20% | 0.180 | 32% |
| F | 24 | 8% | 0.120 | 54% |
| G | 25 | 20% | 0.141 | 40% |
| H | 25 | 20% | 0.175 | 72% |
| I | 25 | 8% | 0.089 | 64% |
| J | 25 | 12% | 0.116 | 64% |
| K | 24 | 17% | 0.081 | 71% |
| L | 25 | 24% | 0.133 | 56% |
| M | 25 | 4% | 0.061 | 40% |
| N | 25 | 24% | 0.197 | 32% |

Adding findings for chapters C-N cost chapters A and B six top-5 cases.
Case by case, what displaced them are mostly real differentials that now
have findings: glomerulonephritis and polyarteritis nodosa against infections
with fever and fatigue, urethritis and prostatic conditions against the
sexually transmitted infections, and dermatitides against rash illnesses.

### Measures that did not help

| Change | PMC top-5 |
|---|---|
| Unbanded findings at 0.5, with a penalty when the case is silent (kept) | 14% |
| Unbanded findings scored on rarity alone (equivalent to assuming they are certain) | 13% |
| Unbanded findings at 0.5 without the silence penalty | 12% |
| `diseaseProcess` as obligate, penalized when unmentioned | 10% (on the earlier corpus, against 12%) |
| Exclusion by consistency, 160 checks on 40 cases | no candidate refuted |

### Reasoning-pitfall cases

Rank of the final diagnosis in six synthetic cases built so that an early
label points elsewhere:

| Case | Pitfall | Rank |
|---|---|---|
| Dengue after a negative malaria smear | anchoring | 2 |
| Hypothyroidism treated as depression | psychiatric labelling | 3 |
| Leptospirosis after a flood | diagnostic momentum | 10 |
| Myocardial infarction called indigestion | premature closure | 13 |
| Pulmonary embolism after a panic attack | anchoring | 34 |
| Pyelonephritis blamed on dementia | framing | 73 |

The engine has no prior label to anchor on, so where it fails here it fails
for a different reason: the extractor read four or five facts from each of
the last three, missing "fainted", "swollen", "coughed up blood", "racing
heart", "vomited", "confused", "passing urine frequently, with pain" and
"lost her appetite", all of which SUMO names in another form.

### Medication check

74 PMC cases (15%) name a drug SUMO has facts about; 11 (2%) get a
drug-induced alternative for a finding; none names two interacting drugs.
SUMO holds 69 drug facts, so this measures the content, not the check.

## Findings about SUMO and sigma-rs

- **SUMO axioms.** The prover found the bronchitis axiom made the KB
  inconsistent and that five "disease-free" axioms held of everyone; both
  are fixed (PR 801). Validation also forbids an existential in an
  antecedent, so the fix states each as a disjunction.
- **Inheritance between conditions entails nothing.** SUMO states
  `subAttribute` inheritance over `property`, and `attribute` is only a
  subrelation of it, so a patient with a condition is never proved to have
  its parent condition. None of the 42 earlier inherited rows is proved
  through the parent link. `MedicalConditions.kif` has 168 `subAttribute` facts and
  states the matching `attribute` rule for one; the Medicine ontology work
  recorded this, and the fix in `Merge.kif` is the maintainer's call.
- **Class-shaped conditions.** Many conditions are SUMO classes rather than
  instances (influenza, myocarditis, otitis media, anaphylaxis, the
  inflammations), so no patient can have them and the engine cannot name
  them; 21 of the 49 DDXPlus conditions are unmappable partly for this
  reason. Whether they should also have condition instances is an open
  design question for Medicine.kif.
- **sigma-rs.** A top-level `forall` in an `ask` conjecture is translated as
  `exists`, so a universal query can be proved vacuously; the tests here are
  written with a named patient instead. In the version used, the second
  `Session` in a process finds no `termFormat` facts. Using the SDK from
  another crate needs the `lexicon` and `native-prover` features and a copy
  of sigma-rs's build settings.

## Limits and next steps

1. **Reading the text.** Lexical matching misses inflected and lay wording.
   The plan's nl2kif-rs path (section 3.3) is the next step, and the
   pitfall and PMC cases are the measure for it.
2. **Content.** 215 PMC cases are never ranked; 17 eligible chapter C-N
   conditions have no usable findings in their Wikipedia articles, and the
   class-shaped conditions cannot carry findings at all.
3. **Findings that are not diagnoses.** `ClinicalFinding` instances such as
   wheezing can rank as candidates; they should be excluded from the
   differential.
4. **Tests.** SUMO does not yet link a `DiagnosticProcess` to the findings
   it reveals (plan item 4, the lab layer), so the next step suggested is a
   finding, not a test.
5. **Drugs.** The DailyMed import (plan item 5) would give the medication
   check something to work with.
6. **Next PRs.** With PR 803 merged, the HPO facts for chapters C-N and the
   neck-stiffness and myalgia findings for meningitis and viral pneumonia
   follow as their own PRs. `MedicalConditions.kif` now formalizes all 1,921
   three-character ICD-10 categories; COVID-19 is the single term `Covid19`,
   which carries both its code and its findings.

## Reproducing

```bash
cargo run --release -p ddx-compile -- --sumo ../sumo --prove all --corpus corpus --report build/coverage.md
```

```bash
cargo run --release -p ddx-eval -- --matrix build/matrix.json --corpus corpus --out build/eval
```

```bash
cargo run --release -p ddx-server -- --matrix build/matrix.json
```

Written with the help of a Frontier model LLM.
