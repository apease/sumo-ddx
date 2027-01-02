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
   stores nothing it is sent, and installs with one command (see
   "Installing the research UI").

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
| Synthetic reasoning-pitfall cases | 12 | CC BY 4.0, written for sumo-ddx |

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

Rank of the final diagnosis in twelve synthetic cases built so that an early
label points elsewhere. "Read" is the lexical extractor on the text; "encoded"
is the hand encoding of the same presentation (below).

| Case | Pitfall | Read | Encoded |
|---|---|---|---|
| Dengue after a negative malaria smear | anchoring | 2 | 2 |
| Hypothyroidism treated as depression | psychiatric labelling | 3 | 2 |
| Leptospirosis after a flood | diagnostic momentum | 10 | 2 |
| Myocardial infarction called indigestion | premature closure | 13 | 1 |
| Pulmonary embolism after a panic attack | anchoring | 34 | 1 |
| Pyelonephritis blamed on dementia | framing | 73 | 1 |
| Bacterial meningitis in a flu outbreak | availability | 23 | 1 |
| Typhoid fever after a positive dipstick | search satisficing | 19 | 3 |
| Lung cancer in a woman who never smoked | representativeness | not ranked | 1 |
| Brucellosis and a weak rheumatoid factor | confirmation bias | 44 | 1 |
| Aplastic anemia referred for nosebleeds | triage cueing | 4 | 1 |
| Lyme disease put down to forestry work | missed exposure | 146 | 7 |

The engine has no prior label to anchor on, so where it fails here it fails
for a different reason: the extractor reads two to eight facts from each
case and misses wording such as "fainted", "swollen", "coughed up blood",
"racing heart", "could not bend her neck forward" and "fingertips were
clubbed", all of which SUMO names in another form. Encoded, eleven of the
twelve rank in the top five. That figure is an upper bound and should be
read as one: the same person wrote the case, chose its diagnosis and encoded
it, and the six cases added last were written with the matrix in view. What
it shows is that the scoring separates these conditions once the findings
are read; the Lyme case stays at 7 because facial palsy and a migrating rash
are findings SUMO does not give it.

### Hand-encoded cases

285 PMC cases, up to twenty-four per ICD-10 chapter (the first twenty-four by
PMC id whose diagnosis is in the matrix), have their presentation findings
written by hand in each case file's `findings` field: 1,908 facts, each with the
sentence it came from, using only the terms the matrix scores. The encoding was
done from the presentation alone, without the diagnosis or the reveal, and a
sentence announcing the diagnosis ("a diagnosis of X was made") was not encoded.
An organism named by a reported laboratory result was encoded; one inferred from
a stain's morphology was not. A reported smoking history is encoded as exposure
to `TobaccoSmoke`, the value of `diseaseCarcinogen` rows, and a denied asbestos
exposure as an absent one. Two cases whose presentation is a bare heading, two
with no patient, one series of three patients, one stillborn foal and one dog
were left out, and `ddx-eval` uses an encoding instead of reading the text
whenever a case has one. Against the lexical extractor on the same cases, in
twelve batches:

| | Batch | Cases | Top-1 | Top-5 | Top-10 |
|---|---|---|---|---|---|
| Lexical | 1 | 26 | 1 | 4 | 6 |
| Encoded | 1 | 26 | 2 | 7 | 8 |
| Lexical | 2 | 26 | 0 | 5 | 6 |
| Encoded | 2 | 26 | 0 | 9 | 11 |
| Lexical | 3 | 27 | 4 | 7 | 9 |
| Encoded | 3 | 27 | 6 | 10 | 11 |
| Lexical | 4 | 27 | 3 | 4 | 6 |
| Encoded | 4 | 27 | 3 | 11 | 14 |
| Lexical | 5 | 28 | 2 | 4 | 6 |
| Encoded | 5 | 28 | 4 | 7 | 8 |
| Lexical | 6 | 26 | 3 | 4 | 6 |
| Encoded | 6 | 26 | 4 | 9 | 9 |
| Lexical | 7 | 26 | 3 | 6 | 8 |
| Encoded | 7 | 26 | 0 | 8 | 10 |
| Lexical | 8 | 24 | 3 | 5 | 6 |
| Encoded | 8 | 24 | 2 | 4 | 6 |
| Lexical | 9 | 25 | 1 | 3 | 4 |
| Encoded | 9 | 25 | 0 | 3 | 5 |
| Lexical | 10 | 19 | 1 | 1 | 4 |
| Encoded | 10 | 19 | 0 | 1 | 3 |
| Lexical | 11 | 17 | 1 | 5 | 9 |
| Encoded | 11 | 17 | 0 | 3 | 4 |
| Lexical | 12 | 14 | 2 | 2 | 3 |
| Encoded | 12 | 14 | 1 | 3 | 3 |
| Lexical | all | 285 | 24 | 50 | 73 |
| Encoded | all | 285 | 22 | 75 | 92 |

So a perfect reader moves this sample from 18% to 26% in the top five, but not
evenly. In the first six batches it is 53 cases against 28; in the last six, 22
against 22, and the lexical reader has more first places (11 to 3). Those later
cases carry somewhat fewer findings (6.2 per case against 7.0), but batch 10, at
8.2, gains nothing either: its diagnoses turn on findings the matrix has no term
for (dark, foul urine for a cystitis, a JAK2 result for polycythemia vera), or
are reached only through a named site (a tongue cancer ranks first lexically,
from "tongue", and 63rd encoded). Batch 11 is the first where the encoding loses
outright (3 against 5 in the top five, 4 against 9 in the top ten). The lexical
reader reads "symptoms of meningitis", a suspicion, as a finding (viral
meningitis 5, encoded 34); takes "a tick crawling over his left hand" as a bite
(Rocky Mountain spotted fever 6, unranked encoded); scores a hemiplegia that the
encoding states as a finding and so cannot also propose; and credits the urethra
a urethral stricture names (7, unranked). A flank pain whose presentation denies
thirteen symptoms is a kidney stone at rank 6 lexically, where the reader
catches only two of the denials, and 97 encoded, where all thirteen count
against it. The lexical reader also misses "neither was there an occupation
related to asbestos exposure" and, since exposures are now scored, lifts a
testicular mesothelioma in batch 4 from 147 to 3 on an exposure the text denies.
Every reported smoking history costs its case rank when encoded, by 13 to 15
places in six of eleven cases (a refractive error in batch 7 leaves the top
ten), since none of the eleven diagnoses is one with a tobacco row. Batch 12
edges ahead in the top five (3 to 2) but has fewer first places (1 to 2), and
the same readings decide it: a pyelonephritis is first lexically, where the
reader takes the denied abdominal pain and dysuria as present and credits the
kidney the text names, and 31st encoded with ten denials; a reactive arthritis
falls from 8 to 53 because the encoding states joint pain where the matrix row
is plain pain; and a lupus ranks 18th lexically only from the skin, heart and
kidney the text names, one of them in "did not have ... kidney disease". The
encoding wins where the finding is stated and the word is not the disease's: a
vitamin A deficiency from vision loss, weight loss and diarrhea (15 to 2), a
urethritis from "pain during urination" (44 to 5), and a bipolar disorder
reached from irritability and intellectual disability (unranked to 17). Two
presentations in the batch are a single sentence giving only the sex and a
history the matrix has no term for (a primigravida, a thyroidectomy), and
neither reader proposes anything for them. The rest of the gap is content and
labels. The cases that rank worse when encoded are as telling as the ones that
rank better. Batch 7 is where the lexical reader wins most at the top (3 to 0):
two of its wins, an eyelid abscess and a duodenal ulcer, come from crediting the
body part the text names (eyelid, duodenum), which every patient has and the
encoding does not state. Batch 8 is the thinnest: five of its presentations give
nothing but the patient's sex, and the lexical reader's small lead comes from
names in the text, such as an inguinoscrotal hernia. The lexical reader puts a
mother's rash and headache during pregnancy on a congenital rubella patient
(rank 5), which the encoding rightly does not (rank 82): SUMO has no way to
state a maternal history, which is the finding that case turns on. Accurate
encodings of patients with many findings (aplastic anemia with 22, two rheumatic
fevers with 18 and 19) rank low because every finding also brings in conditions
that share it. A pneumonia labelled bacterial whose SARS-CoV-2 test was positive
falls from rank 6 to 107 once the organism is encoded, since the case reports
both infections and the label picks the other. Some labels cannot be reached
from any reading: a hypereosinophilic syndrome is labelled Pruritus from the
"itching" in its title, and a carboplatin-induced hematuria is labelled from a
presentation that stops before the drug is given. A report of smoking cessation
after a head injury is labelled NicotineDependence, and the presentation is the
injury. Cavitary lung lesions are labelled DentalCaries, two years of backache
PulmonaryHeartDisease, a femur fracture Poliomyelitis, scalp wounds with
quadriplegia Depression, a fibroid embolization AcuteKidneyFailure, a cerebral
vasculitis with cryoglobulins ProstateCancer, a dry cough with wheezing
MyelodysplasticSyndrome, a diabetes follow-up Pruritus, a transfusion during a
laparotomy Hematuria, optic nerve hypoplasia Proteinuria, and a dental infection
spreading into the neck AnginaPectoris, from the "angina" of Ludwig's angina. A
condition the presentation already names (Bell's palsy, osteoarthritis,
blindness, rheumatoid arthritis) is a finding, not a candidate, so naming it
does not rank it. The headline PMC figures above were measured before the
encodings; a rerun scores these 285 from their encodings.

### Medication check

74 PMC cases (15%) name a drug SUMO has facts about; 11 (2%) get a
drug-induced alternative for a finding; none names two interacting drugs.
SUMO holds 69 drug facts, so this measures the content, not the check.

### Reading the text with nl2kif-rs

The cases read from text (PMC, the pitfall cases and DDXPlus, 783 cases and
11,238 sentences) were translated by nl2kif-rs after phase 9 of its plan
(`docs/plan-nl2kif-fixes.md`), with a grammar built from SUMO master
`8d921b5e`, which includes the English names of SUMO PR 809. Each case's
person is one constant in every formula about them, and the facts the
formulas state about that constant are the case's findings. A grammar built
later from SUMO master `d46bc76b` (after SUMO PR 812) gives the same
translations of these sentences, so the same scores:

| Reader | PMC top-5 | PMC MRR | DDXPlus top-5 | Pitfall ranks |
|---|---|---|---|---|
| lexical | 14% (69) | 0.102 | 35% | 2, 3, 10, 13, 34, 73 |
| nl2kif-rs alone | 0% | 0.000 | 0% | none ranked |
| nl2kif-rs, lexical on the sentences it does not translate | 14% (69) | 0.102 | 35% | 2, 3, 10, 13, 34, 73 |
| both on every sentence | 14% (69) | 0.102 | 35% | 2, 3, 10, 13, 34, 73 |
| with `--drop-modifiers`: nl2kif-rs, lexical fallback | 13% (67) | 0.097 | 35% | 2, 3, 10, 13, 34, 73 |
| with `--drop-modifiers`: both on every sentence | 14% (69) | 0.102 | 35% | 2, 3, 10, 13, 34, 73 |

nl2kif-rs translates 80 of the 11,238 sentences (279 with
`--drop-modifiers`, which drops a phrase it cannot read); 376 more are
DDXPlus questions ("Do you have ...?"), which it reads as questions and not
as findings. Only 13 cases get any fact from it, 9 present and 27 ruled
out, mostly lists of denied findings ("He denied epistaxis, diarrhea, or
melena."). Of the 32 pitfall sentences it translates 3: "His joints
ached.", "She had no fever." and "Her pulse was slow.". The rest are, as in
most case text, long sentences of several clauses with prepositional
phrases ("came to the emergency department with sudden shortness of breath
and a racing heart"), which none of its constructions covers. With
`--drop-modifiers` the fallback loses two cases, because a sentence it now
translates without a fact about the patient is no longer read lexically.

So the nl2kif-rs path does not yet change the ranking. It reads the short
finding sentences correctly, and keeps a relative's findings apart from the
patient's, but case text needs the long sentences read first: clauses joined
with "and", "with" and "after", prepositional phrases, numbers with units,
and DDXPlus's questions rewritten as statements (plan item D9).

### DDXPlus as statements (2027-01-01)

Plan item D9 is done: `tools/ddxplus.py` writes each DDXPlus evidence as the
statement a "yes" makes true, from the reviewed table
`tools/ddxplus-statements.tsv` ("She has a cough." for "Do you have a
cough?", "She has pain in the right hypochondrium." for "Do you feel pain
somewhere? hypochondrium(R)."), and the opening as "The patient is a
49-year-old female.". The same 279 cases are chosen (a case is still left out
when its DDXPlus questions name the diagnosis), with the same fields but the
presentation. nl2kif-rs also keeps later sentences of a case about its
patient (its `doc/discourse-20270101.md`): before, "Her symptoms", and the
WordNet senses of "pain" and "heavy" that name a person, could start a
second person that later pronouns referred to.

By then 134 PMC cases and the 6 pitfall cases read from text before had
hand-encoded findings, so 643 cases (364 PMC and 279 DDXPlus, 9,195
sentences) are read from text. With the grammar of SUMO `d46bc76b`:

| | Before | After |
|---|---|---|
| DDXPlus sentences translated | 7 of 4,907 | 1,596 of 4,528 |
| PMC sentences translated | 54 of 4,667 | 54, the same translations |
| with `--drop-modifiers` | 204 | 1,940 |

| Reader | PMC top-5 | DDXPlus top-5 | DDXPlus MRR |
|---|---|---|---|
| lexical, DDXPlus as questions | 18% (90) | 35% (98) | 0.277 |
| lexical, DDXPlus as statements | 18% (90) | 35% (97) | 0.270 |
| nl2kif-rs alone | 9% (44) | 5% (14) | 0.047 |
| nl2kif-rs, lexical on the sentences it does not translate | 18% (89) | 32% (89) | 0.264 |
| both on every sentence | 18% (90) | 36% (100) | 0.289 |

The PMC figure of "nl2kif-rs alone" is that of the hand-encoded cases, which
no reader changes. Reading
both ways gives the best DDXPlus ranking, 100 of 279 in the top 5. nl2kif-rs
alone, or as the first reader, does worse: of the sentences it translates,
some give no fact about the patient ("The pain radiates to the lower chest."
is about the pain, "Her pain is burning." gives no finding), and the lexical
reading of them is then lost. The lexical reader loses one case on the
statements: DDXPlus's "Where is the swelling located? nowhere." read as
swelling present, and "She has no swelling." is read as swelling absent.

### Shortened sentences read lexically too (2027-01-02)

With `--drop-modifiers`, nl2kif-rs translates a sentence after dropping the
words it does not know, and its translation says nothing of what they named:
"he complained of fever, chills, malaise, headaches, ..." gives fever, chills,
malaise and abdominal pain, not headaches. The `fallback` reader now also reads
these sentences lexically (nl2kif-rs marks them with a "not translated" comment),
as it reads the sentences nl2kif-rs does not translate. With the PMC changes of
nl2kif-rs's `doc/pmc-sentences-20270101.md`, on the same 643 cases:

| `--drop-modifiers`, lexical fallback | PMC top-5 | PMC MRR | DDXPlus top-5 | DDXPlus MRR |
|---|---|---|---|---|
| before | 87 | 0.117 | 89 | 0.263 |
| nl2kif-rs's PMC changes | 88 | 0.117 | 89 | 0.263 |
| and shortened sentences read lexically too | 89 | 0.122 | 89 | 0.264 |
| without `--drop-modifiers` | 89 | 0.122 | 89 | 0.264 |

So `--drop-modifiers` no longer costs the fallback any case; it still gains
none in the top 5. Of the 36 cases whose facts it changes, the ranks of 3 get
better (scrub typhus from 69th to 33rd) and of 2 worse (murine typhus from
112th to 125th, furuncle from 69th to 85th).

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
- **SUMO can strike almost nothing off a differential.** Exclusion by
  consistency refuted no candidate in 160 checks because it needs a fact
  that a patient with the condition must, or must not, have. SUMO states one
  `ObligateFinding` fact (hyperglycemia in the hyperosmolar hyperglycemic
  state) and no `ExcludedFinding` facts, inheritance between conditions does
  not reach `attribute` (above), and the `Prostate` and `Testis` axioms do
  not make the patient male. SUMO tests MDC1472-MDC1478 formalize this: the
  one exclusion that closes, consistency controls for three pitfall cases,
  and the two gaps as negative tests to invert when they are closed.

## Limits and next steps

1. **Reading the text.** Lexical matching misses inflected and lay wording.
   The nl2kif-rs path is connected (above), but nl2kif-rs translates under
   3% of the case sentences, too few to change the ranking; its long
   sentences are the next step there.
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

## Installing the research UI

The research UI installs on macOS (Apple Silicon or Intel) or Linux
(x86_64) with one command pasted into Terminal:

```bash
curl -fsSL \
  https://raw.githubusercontent.com/apease/sumo-ddx/main/install.sh | bash
```

It downloads the latest release (v0.1.0: about 2 MB, the server, the example
cases and the findings matrix built from SUMO `fb71001a`), checks its
SHA-256 sums, and installs it in one folder with no administrator password:
`~/Library/Application Support/sumo-ddx` on macOS, `~/.local/share/sumo-ddx`
on Linux. The installer picks the build for the computer's chip itself.

- **macOS:** open **sumo-ddx** from the Applications folder in your home
  folder (Finder > Go > Home > Applications). It starts the server and opens
  the page at `http://127.0.0.1:8765/`; **Stop sumo-ddx** stops it.
- **Linux:** run `sumo-ddx`, or open it from the applications menu;
  `sumo-ddx stop` stops it.
- **Updating:** run the same command again.
- **Removing:** `sumo-ddx uninstall` on Linux; on macOS,

  ```bash
  "$HOME/Library/Application Support/sumo-ddx/sumo-ddx" uninstall
  ```

The macOS server is signed ad hoc on the Mac (Apple Silicon needs a
signature to run it) and not with an Apple Developer ID; Gatekeeper does not
check it, because files downloaded with `curl` are not marked as downloaded.
Like the rest of sumo-ddx, it is for research only: it is not a medical
device, gives no medical advice, and must not be used with real patient
data. Releases are published with `tools/release.sh` (see README.md).

## Reproducing

```bash
cargo run --release -p ddx-compile -- --sumo ../sumo --prove all --corpus corpus --report build/coverage.md
```

```bash
cargo run --release -p ddx-eval -- --matrix build/matrix.json --corpus corpus --out build/eval
```

```bash
cargo run --release -p ddx-eval -- --corpus corpus --write-nl2kif-input build/nl2kif/input.txt
nl2kif translate GRAMMAR --discourse --tense ignore --process-types none --no-frontier --no-transcript --no-ask --kif-out build/nl2kif/corpus.kif < build/nl2kif/input.txt
cargo run --release -p ddx-eval -- --matrix build/matrix.json --corpus corpus --nl2kif build/nl2kif/corpus.kif --reader fallback --out build/eval-fallback
```

```bash
cargo run --release -p ddx-server -- --matrix build/matrix.json
```

Written with the help of a Frontier model LLM.
