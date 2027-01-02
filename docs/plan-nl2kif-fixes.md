# Plan: fixing nl2kif-rs for clinical case text

> **Research use only.** This plan is about translating published case text
> into SUO-KIF for sumo-ddx, a research program. It is not medical advice.

Date: 2026-12-28.

The evidence is the run of sumo-ddx's 783 cases through nl2kif-rs
(`docs/report-clinical-cases.md`) and the 97 tests in nl2kif-rs
`tests/clinical-tests.txt`:
- 2% of 6,670 unique sentences translate;
- 0 of the 1,858 sentences that name a finding translate correctly;
- 6 of the 97 tests pass.

## 1. Every issue found

Grouped by where the fix belongs. "Sentences" is the number of failing
unique sentences that name a finding and show the issue. The counts overlap.

### A. Wrong readings of sentences that do parse

| # | Issue | Example: input -> output today | Sentences |
|---|---|---|---|
| A1 | "has F" uses whatever relation has a "has" template, even against its `domain` | "The patient has a fever." -> `windRelativePosition`; "has fever" -> `possesses`; "has high blood pressure" -> `vegetationTypePattern`; "has loss of appetite" -> `equipmentCount` | every finding sentence |
| A2 | Type fit only adds to the score; a reading that breaks a `domain` is kept, and often wins | 8 of the 19 category 1 tests win with a domain violation | every sentence |
| A3 | "has F" for a process class gives `propertyAmenity` | "She has a headache." -> `(propertyAmenity ?SHE Headache)` | every finding sentence |
| A4 | A WordNet sense outranks SUMO's own term of the same name | "syncope" -> `LinguisticExpression`; "pallor" -> `ColorAttribute`; "hemoptysis", "jaundice", "cough" -> `PathologicProcess` | many |
| A5 | A multiword SUMO name loses to a reading of its parts | "stiff neck" -> a Neck with a `SubjectiveWeakNegativeAttribute` (not `NeckStiffness`); "sore throat" (not `Pharyngitis`); "high blood pressure" | many |
| A6 | An attribute noun becomes "an Object with that attribute" | "She has a rash." -> an `Object` with `(attribute ?R Rash)` that she possesses | many |
| A7 | Negation is lost or inverted | "She denies chest pain." asserts `(instance ?C ChestPain)`; "There was no fever." -> `(color ?THERE ?F)`; "She is not febrile." -> not some `DiseaseOrSyndrome` | 412 |
| A8 | Adjective and verb findings get the wrong sense | febrile -> some `DiseaseOrSyndrome`; dizzy -> `PsychologicalDysfunction`; tired -> `RecreationOrExercise`; pale -> `(color ?SHE White)`; fainted -> `BiologicalProcess`; coughed -> `Exhaling`; swollen -> `Increasing`; racing heart -> `Racing` | 143 |
| A9 | Undefined lower-case symbols in output | "She lost weight." -> `(loss ?SHE weight)`; "loss of appetite" -> `... loss)` | few, but always wrong |
| A10 | "of" read as a function | "no evidence of bleeding" -> `(MonthFn ?E Bleeding)`; "a history of two weeks" -> `(MonthFn ?H TimeDuration)` | many |
| A11 | Common clinical words take odd senses | normal -> `NormativeAttribute`; unremarkable -> `SubjectiveStrongNegativeAttribute`; physical -> `FeelingEnergetic`; rest (of) -> `Quantity`; elevated -> `MotionUpward`; past (history) -> `Verb` | many |
| A12 | Exam and test frames use display relations | "Examination revealed hepatomegaly." -> `(guiElementUncovered Pursuing Hepatomegaly)`; "showed a rash" -> `displayedUpon`; "A culture grew Salmonella." -> a `SubjectiveAssessmentAttribute` as agent | 338 |
| A13 | A site garbles the finding | "pain in her abdomen" -> `(SpeedFn Pain ?A)`; "edema in her leg" -> `(EdemaFn ?L)` plus a second `?SHE` | 476 |
| A14 | "presented with F" is a `Demonstrating` whose instrument is F | "She presented with fever." | 175 |
| A15 | Measurements take wrong units and relations | "temperature was 39 degrees" -> `AngularDegree` of a `Perception`; "temperature of 39 C" -> `equipmentCount` | 163 |
| A16 | "takes DRUG" is some `IntentionalProcess` | "She takes aspirin." | few |

### B. Sentences that do not parse

| # | Issue | Example | Sentences |
|---|---|---|---|
| B1 | Coordinated noun phrases in object position | "She has a cough and a fever."; "fever, cough and dyspnea" (every word known) | 1,258 |
| B2 | One unknown function word loses the whole sentence | "with" (713 finding sentences), "to" (550), "in" (357), "for" (316), "at", "after", "by", "from", "also", "but", "any", "did" | 1,343 |
| B3 | Hyphenated attributive ages | "A 45-year-old man ..." (388 of 498 PMC openings); "an eight-year-old", "a 15-day-old" | 351 |
| B4 | "complained of", "complaints of", "admitted with" | "She complained of a headache." | 175 |
| B5 | Duration and onset | "for three days", "since", "ago", "seven-day history" | 181 |
| B6 | Number words | two, three, one, four, five, six, eight, ten; "twice", "once" | 156 at most per word |
| B7 | Lab units and abbreviations | mmHg, mg/dL, g/dL, mmol/L, mg/L, ng/mL, U/L, IU/L; CRP, CSF, PCR, BP | 163 |
| B8 | Possessive "'s" | "patient's" (41); with a typographic apostrophe (68) | 188 |
| B9 | Non-ASCII typography | U+2019, degree sign, multiplication sign, micro sign, non-ASCII hyphens: 637 sentences contain one | 637 (all sentences) |
| B10 | Medical adjectives and names not in the lexicon | erythematous, epigastric, inguinal, left-sided, mellitus, c-reactive, hepatosplenomegaly, procalcitonin, nuchal, pruritic | 15 to 65 each |
| B11 | Verb-phrase findings | "coughed up blood", "vomited twice", "pain when she urinates" | part of A8 |
| B12 | A leading "When" taken for a question | "When ..., ..." statements | 22 |
| B13 | Questionnaire text (DDXPlus) | "Do you feel pain somewhere? lower chest." | 22 |

### C. Discourse: one patient per case

| # | Issue | Example |
|---|---|---|
| C1 | `translate` quantifies a new person in every sentence | each sentence has its own `?SHE` |
| C2 | "The patient" does not corefer with the case's person | "The patient has jaundice." after "A woman has a fever." |
| C3 | A finding with no stated bearer is about no one | "There was no lymphadenopathy." |
| C4 | Possessive "her" introduces a new person | "Her father had hypertension." |
| C5 | A relative's condition must not become the patient's | family history sentences |

### D. Content and setup outside the parser

| # | Issue | Where |
|---|---|---|
| D1 | The shipped `sumo.grammar` (SUMO of 2026-11-25) predates `MedicalConditions.kif` | nl2kif-rs build |
| D2 | `Fever`'s English name is "a fever", with the article | SUMO |
| D3 | Missing English names: febrile, tired (`Fatigue`), fainted (`Syncope`), cough up blood (`Hemoptysis`), racing heart (`Palpitation`), swollen (`Edema`), enlarged liver, swollen lymph nodes, diabetes mellitus, low platelet count | SUMO |
| D4 | Three palpitation terms with one name: `Palpitation`, `HeartPalpitation`, `HeartPalpitations` | SUMO |
| D5 | `DiabetesGestational` and `GestationalDiabetes` share "gestational diabetes" | SUMO (maintainer's call) |
| D6 | No class for a physical or medical examination; `Electrocardiogram` is a `FactualText` | SUMO |
| D7 | No `Epigastrium`; descriptive adjectives lack names | SUMO |
| D8 | Class-shaped conditions (influenza, myocarditis, otitis media, anaphylaxis) cannot be `(attribute P X)` | SUMO, Medicine.kif design |
| D9 | DDXPlus evidence is written as questions | sumo-ddx `tools/ddxplus.py` |

## 2. Goal and decisions

**Goal (stated 2026-12-28): extend the existing nl2kif-rs grammar, not
replace it.** After every phase nl2kif-rs must still translate every
sentence it translates correctly today, in the same way, and in addition
handle the sentences sumo-ddx needs. Every change below is therefore an
addition (a new construction, a new lexical preference, a new reading) or a
narrowing that removes only readings that were wrong. A changed translation
of a sentence that is right today is a regression, whatever the phase.


1. **Java parity.** nl2kif-rs was built to give output identical to the Java
   nl2kif, byte for byte (`doc/design-decisions.md`, section 7). Every fix
   below changes output. **Decided 2026-12-28: nl2kif-rs leaves parity and
   becomes the reference.** The fixes are made in nl2kif-rs only, and
   `tools/compare.sh` is kept only as a record of the port. Leaving parity
   means new output for sentences nl2kif gets wrong or cannot read; it does
   not permit changing output it gets right (see the goal).
2. **Where the work is done.** nl2kif-rs has so far been developed in a
   claude.ai conversation and applied with `update.sh` from a zip.
   **Decided 2026-12-28: the fixes are made in a Claude Code session in the
   nl2kif-rs repository**, with this plan and `tests/clinical-tests.txt` as
   the brief. Commits go to the repository directly; `update.sh` is no
   longer the route for these changes.
3. **Rejecting versus ranking.** A2 can make type violations fatal or only
   rank them last. **Decided 2026-12-28: readings with wrong argument types
   are thrown out**, for every relation argument with a declared `domain`, so
   a wrong reading is never returned. Under the goal this is a narrowing that
   may remove only wrong readings: a reading that a passing test expects, or
   that the reference set (phase 0) holds as right, must never be thrown out.
   If one breaks a declared `domain`, that is a finding about the test or
   about SUMO's `domain` statement, to be resolved case by case, not a
   reason to drop the reading. Sentences whose only reading was ill-typed
   lose a translation that was wrong anyway; phase 1 reports how many.

## 3. The plan

Each phase ends with `nl2kif status` on `tests/clinical-tests.txt`, the
general suite `tests/nl2kif-tests.txt` and `selftest`, compared against the
previous phase. Non-regression is a hard gate, not a target:
- every general test that passes today (204 of 220) still passes;
- every template round trip that passes today (2,287 of 2,340) still passes;
- every clinical test that passes still passes;
- every translation in the reference set (phase 0) is unchanged, or the
  change is reviewed and shown to correct a wrong translation.

Each phase also reruns the corpus and reports the finding-sentence numbers
from section 1.

### Phase 0: baseline and harness (small)
- Build the grammar from current SUMO master (D1), and have `build.sh`
  warn when the grammar predates the checkout.
- Add a script that runs a sentence file through `translate --kif-out` and
  tallies translated / correct-shape / failure reasons, so every phase
  reports the same numbers.
- Record a reference set of today's translations: every sentence of
  `tests/nl2kif-tests.txt`, `tests/temporal-tests.txt`, the selftest round
  trips and the 2,932 sentences of `tests/data/batch-sentences.txt`, with their current best
  readings. A second script diffs a later build against it, listing each
  changed translation for review.
- Done when: the baseline and reference set are recorded (6 of 97 clinical
  tests pass).

### Phase 1: lexical priority and type rejection (A2, A4, A5, A9; fixes most of A1)
- Code: `parser/terms.rs` (`accept`, `head_classes`, `noun_phrase`),
  `grammar.rs` (`add_term_prior`, `prefer_term`), `taxonomy.rs` (`fit`).
- In `accept`, drop a reading whose argument fails `taxonomy.fit` for a
  relation with a declared `domain`, not only for wordless templates
  (decision 3). Report how many general tests and round trips change.
- Give a phrase that is a SUMO `termFormat` of a symbol a higher prior than
  any WordNet-mapped sense of the same phrase (`prefer_term` at build time).
- Prefer the longest known phrase: a multiword `termFormat` beats a reading
  of its parts.
- Never emit a symbol that is not a SUMO term or a project term (A9); the
  existing invented-term check must cover relation arguments too.
- Expected: the `windRelativePosition`, `possesses`, `vegetationTypePattern`,
  `equipmentCount` and WordNet-sense failures of category 1 go away.
- Done when: category 1 has no domain-violating winner, and "syncope",
  "pallor", "stiff neck", "sore throat", "high blood pressure" give their
  SUMO terms.

### Phase 2: the meaning of "has F", "is ADJ" and finding verbs (A1, A3, A6, A8, A16, B11)
- Code: `parser/sentence.rs` (copula and "have" clauses), `parser/clauses.rs`
  ("most specific attribute relation"), `word_net.rs`.
- "X has F": `(attribute X F)` when F is an instance of `DiseaseOrSyndrome`
  or another attribute; an instance of F with `experiencer X` when F is a
  process class. Do not turn an attribute noun into "an Object with the
  attribute" (A6) when the subject can bear it.
- "X is/was/felt ADJ": map the adjective to its noun's finding through
  WordNet derivational links (febrile -> fever) when ADJ names one; same
  for finding verbs (fainted, vomited, coughed, coughed up blood).
- "takes DRUG": `Ingesting` with the drug as patient.
- Done when: categories 1 and 7 pass, except items that wait on SUMO names
  (D3).

### Phase 3: clinical negation (A7)
- Code: `parser/sentence.rs` (negation), `parser/modal.rs`.
- "no F", "without F", "denied/denies F", "negative for F", "absence of F",
  "there was no F", "not ADJ", "afebrile", "nor": the negation of the phase 2
  formula, never an assertion of F.
- A list under one negation is negated member by member (needs phase 4 for
  lists; do singletons first).
- Done when: category 4 passes and no test in any category asserts a finding
  its sentence negates.

### Phase 4: noun-phrase coordination (B1)
- Code: `parser/terms.rs` (`read_term`, `group`), `parser/render.rs`.
- Read "A, B(,) and/or C" in an argument slot and distribute the clause over
  the members: a conjunction for "and", a disjunction for "or". The README
  already lists this as a known gap.
- Done when: category 2 passes, and the list tests of categories 4 and 5
  pass with phases 3 and 5.

### Phase 5: adjuncts and robustness (B2, B5, B6, A13, A14, B4)
- Code: `parser/mod.rs` (top level), `parser/sentence.rs` (time phrases),
  `parser/clauses.rs`.
- Cover the clinical uses directly: "with" (presented with, a woman with
  diabetes, fever with chills), "in/on/over PART" (sites, A13), "for N
  days", "since", "after", "ago", "also", "but"; number words and
  "once/twice".
- Robust fallback: when a sentence fails, drop the smallest unparsed adjunct
  (a prepositional phrase, a sentence adverb, a leading time phrase or a
  parenthesis), parse the rest, and write the dropped text as a comment in
  `--kif-out`.
- "presented with F", "complained of F", "admitted with F": state F of the
  subject (A14, B4).
- Done when: categories 3, 8 and 10 pass, and the share of corpus sentences
  with one unknown word that still fail is under a tenth of the 1,180 today.

### Phase 6: the case-opening sentence (B3)
- Code: `tokenizer.rs`, `parser/terms.rs`.
- "A N-year-old man", spelled-out ages, and other units (day, week, month)
  give `(age X (MeasureFn N YearDuration))` and the matching unit.
- Done when: category 5 passes.

### Phase 7: one patient per document (C1-C5)
- Code: `discourse.rs`, `translate.rs`, `main_cmd.rs`.
- A document mode for `translate` (for example `--discourse`) that keeps
  chat mode's discourse across the lines of one input, with a blank line or
  marker between cases.
- Resolve "the patient", "he/she", possessives, and findings with no stated
  bearer to the case's person; keep relatives distinct, using `father`,
  `mother` and the like, or `familyHistory`.
- Done when: category 6 passes.

### Phase 8: exams, measurements and tokens (A10, A11, A12, A15, B7-B10, B12)
- Code: `tokenizer.rs`, `parser/clauses.rs` (measurement), `parser/terms.rs`.
- Fold typographic apostrophes, quotes and dashes to ASCII before lookup;
  read "N's" as a possessive; split "37C" and "2cm".
- "EXAM revealed/showed F" and "a culture of SITE grew ORGANISM": F of the
  patient, the organism `located` in the patient.
- "temperature of N C/F", "N degrees Celsius": `(measure X (MeasureFn N
  CelsiusDegree))`; clinical units as `UnitOfMeasure` names.
- Senses for normal, unremarkable, elevated, physical, past, rest-of that
  fit clinical text; "of" as a function only when the template is a
  function template whose argument types fit.
- A leading "When" with no question mark is a conditional (B12).
- Done when: categories 9, 12 and 13 pass, except items that wait on SUMO.

### Phase 9: SUMO content (separate SUMO PRs, in parallel)
- D2 to D7 as SUMO pull requests in the usual "File.kif: subject" style,
  each with its own tests; D5 and D8 only with the maintainer's word.
- D9 in sumo-ddx: rewrite DDXPlus evidence as statements in
  `tools/ddxplus.py`. Done 2027-01-01 (`tools/ddxplus-statements.tsv`; results
  in `docs/report.md`).

### Phase 10: connect to sumo-ddx
- Replace sumo-ddx's lexical extractor with nl2kif-rs output for case text,
  keeping the lexical extractor as a fallback, and compare PMC top-5 and the
  pitfall ranks (2, 3, 10, 13, 34, 71 today).

## 4. Order and dependencies

```
Phase 0 -> Phase 1 -> Phase 2 -> Phase 3
                          \-> Phase 4 -> (lists in 3 and 5)
           Phase 1 -> Phase 5 -> Phase 6
           Phase 2 -> Phase 7
           Phase 1 -> Phase 8
Phase 9 runs alongside; Phase 10 after 2, 3 and 4 at least.
```

Phases 1 to 4 carry most of the gain: together they turn the 1,858 finding
sentences from 0 usable translations into the shapes sumo-ddx reads, for the
short sentences. Phase 5 then brings in the long sentences, which are most
of the corpus.

Written with the help of a Frontier model LLM.
