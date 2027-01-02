# sumo-ddx

Differential diagnosis over the [SUMO](https://www.ontologyportal.org/)
medical and pharmacology ontologies, using
[sigma-rs](https://github.com/ontologyportal/sigma-rs) for reasoning.

> **Research use only.** This project studies how far a formal ontology and
> automated theorem proving can support diagnostic reasoning. It is not a
> medical device, does not give medical advice, and must not be used to
> diagnose or treat anyone. It accepts no real patient data.

## Status

Phase 5: the research UI and write-up. Phases 0 to 4 are done, apart from
the HPO facts for chapters C-N, which wait on SUMO PR 803; see
`docs/report.md` for the method and results.

| Path | Content |
|---|---|
| `crates/ddx-engine` | Case model, findings matrix, patient-level facts, lexical extraction, scoring and exclusion |
| `crates/ddx-compile` | Builds the matrix from SUMO, proves its patient-level rows with Vampire, and reports coverage |
| `crates/ddx-eval` | Ranks every corpus case against the matrix and reports top-k accuracy |
| `crates/ddx-server` | Research UI: a local web page and JSON API showing the ranking, the SUMO facts and proofs behind it, the next findings to check and the medication check |
| `docs/report.md` | Method, results and limits |
| `schema/case.schema.json` | The case file format, for tools outside Rust |
| `tools/collect_pmc.py` | Collects open-access case reports from PubMed Central |
| `tools/ddxplus.py` | Writes DDXPlus test patients as case files under `corpus/ddxplus/`; `tools/ddxplus-sumo.tsv` is its reviewed table of DDXPlus to SUMO conditions |
| `tools/import_hpo.py` | Writes SUMO's `HPOFindings.kif` from HPO's Orphanet annotations, mapped through MONDO; `tools/hpo-sumo.tsv` is its reviewed table of HPO to SUMO terms |
| `corpus/` | Published cases, one JSON file each; see `corpus/README.md` |

## Sources

Only content that can be published is used: the case text, our encoding of
it, and anything added to SUMO from it. Every case file records its source,
licence and attribution.

## Installing

On macOS (Apple Silicon or Intel) or Linux (x86_64), paste this into
Terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/apease/sumo-ddx/main/install.sh | bash
```

It downloads the latest release (about 2 MB: the server, the example cases
and the findings matrix), checks its SHA-256 sums, and installs it in one
folder with no administrator password: `~/Library/Application Support/sumo-ddx`
on macOS, `~/.local/share/sumo-ddx` on Linux. On macOS it then makes two
apps in the Applications folder of your home folder: **sumo-ddx**, which
starts the server and opens the page at `http://127.0.0.1:8765/`, and **Stop
sumo-ddx**. On Linux the command is `sumo-ddx` (`start`, `stop`, `status`).
Running the installer again updates it, and

```bash
"$HOME/Library/Application Support/sumo-ddx/sumo-ddx" uninstall
```

removes it (on Linux, `sumo-ddx uninstall`).

The macOS server is not signed with an Apple Developer ID: the installer
downloads with `curl`, which macOS does not mark as downloaded, so Gatekeeper
does not check it, and it signs the server ad hoc on the Mac, which Apple
Silicon needs.

To publish a release, build the matrix (below), then run
`tools/release.sh vX.Y.Z` on `main`: it attaches the matrix to a new GitHub
release, and `.github/workflows/release.yml` then builds the server for each
platform, installs it with `install.sh` to check it, and attaches the
archives.

## Building

```bash
cargo test
```

```bash
python3 tools/collect_pmc.py --sumo ../sumo --out corpus/pmc --target 200
```

```bash
cargo run --release -p ddx-compile -- --sumo ../sumo --prove all --corpus corpus --report build/coverage.md
```

`ddx-compile` needs Vampire on `PATH` (or `--vampire PATH`). It writes
`build/matrix.json`: every condition, and every row SUMO states or implies
about it, with the proof of each site and pathogen row. Each proof is from
the hypothesis that a fresh constant `DdxPatient` is a human with the
condition, and is also tried without the condition; a row whose proof does
not need the condition is marked trivial. Before proving, it checks that
`DdxPatient` cannot be proved to be a plant.

```bash
cargo run --release -p ddx-eval -- --matrix build/matrix.json --corpus corpus --out build/eval
```

```bash
cargo run --release -p ddx-server -- --matrix build/matrix.json
```

`ddx-server` serves the research UI on `http://127.0.0.1:8080` (`--bind`
to change), with one published case per chapter to load as an example
(`--corpus`). It stores nothing it is sent.

`ddx-eval` writes `build/eval/metrics.md`, `results.json`, and one report per
case under `cases/` with every term of every top candidate's score. A case
file with no `findings` is read lexically: the English names of matrix
values in its presentation, with negation and "normal" cues. Add
`--exclude-top N --sumo ../sumo` to check the top N candidates of each case
for consistency with the case, with Vampire.

Such a case can instead be read by [nl2kif-rs](https://github.com/apease/nl2kif-rs):
`--write-nl2kif-input FILE` writes the cases as nl2kif-rs input, one case per
`--- ID` line, which `nl2kif translate GRAMMAR --discourse --tense ignore
--process-types none --no-frontier --no-transcript --no-ask --kif-out KIF`
translates; `--nl2kif KIF --reader nl2kif|fallback|union` then reads the
facts its translations state about each case's patient (`fallback` adds the
lexical reading of the sentences nl2kif-rs did not translate, or translated
only after dropping words with `--drop-modifiers`, `union` that of every
sentence). The default `--reader lexical` is the lexical reading alone.

```bash
python3 tools/import_hpo.py --sumo ../sumo --sources build/sources --out build/hpo
```

`import_hpo.py` reads `phenotype.hpoa`, `hp.obo` and `mondo.obo` from
`build/sources/` (download them from the HPO GitHub releases and
purl.obolibrary.org) and writes `HPOFindings.kif` with review lists of the
diseases and findings it could not map. Only Orphanet's rows are used, and
its NOT rows are held for review rather than stated as excluded.

The matrix reads every relation SUMO declares a `subrelation` of one it
knows, so `diseaseProcess` facts are findings. A finding with an HPO band
weighs as the band's midpoint; a `diseaseProcess` finding weighs as
obligate, but a case that does not mention one is no evidence against it.
A finding with no band has an unknown frequency, and weighs at 0.5, the
expected value of an unknown frequency under a uniform prior.

Besides findings, sites, tissues and pathogens, the scorer reads three
kinds of row as facts about the patient: a `diseaseToxin` value as a toxin
located in the patient (the rule SUMO states for it), a `diseaseVector`
value as the patient having been bitten by an animal of that class, and a
`diseaseCarcinogen` value as the patient having been exposed to that
substance (SUMO's rule for it, without the time). A toxin is inferred from
the disease rather than reported, and an exposure is seldom stated, so one a
case does not mention is no evidence against the condition; a denied
exposure is no evidence either, since patients often miss or forget one,
such as a tick bite. On the corpus this moves five vector-borne cases up
(Rocky Mountain spotted fever from 127 to 35 and from 32 to 6, Lyme disease
from 32 to 11, ehrlichiosis from 10 to 2, tularemia from 3 to 1) and one
down, where the lexical reader misses a negation.

English names are read from a separate KB: the proving files plus
`domainEnglishFormat.kif` (`--name-files`), which slows every proof.

`.cargo/config.toml` copies the compile-time settings sigma-rs keeps in its
own `.cargo/config.toml`; keep it in step with the sigma-rs tag in the
workspace `Cargo.toml`.

## Licence

Code: GPL-3.0 (`LICENSE`). Case files keep the licence of their source,
stated in each file; see `corpus/README.md`.
