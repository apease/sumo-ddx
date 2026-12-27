# sumo-ddx

Differential diagnosis over the [SUMO](https://www.ontologyportal.org/)
medical and pharmacology ontologies, using
[sigma-rs](https://github.com/ontologyportal/sigma-rs) for reasoning.

> **Research use only.** This project studies how far a formal ontology and
> automated theorem proving can support diagnostic reasoning. It is not a
> medical device, does not give medical advice, and must not be used to
> diagnose or treat anyone. It accepts no real patient data.

## Status

Phase 1: the findings matrix. Phase 0 (the case model and corpus) is done.

| Path | Content |
|---|---|
| `crates/ddx-engine` | Case model (`case.rs`) and findings matrix (`matrix.rs`) |
| `crates/ddx-compile` | Builds the matrix from SUMO, proves its patient-level rows with Vampire, and reports coverage |
| `schema/case.schema.json` | The case file format, for tools outside Rust |
| `tools/collect_pmc.py` | Collects open-access case reports from PubMed Central |
| `corpus/` | Published cases, one JSON file each; see `corpus/README.md` |

## Sources

Only content that can be published is used: the case text, our encoding of
it, and anything added to SUMO from it. Every case file records its source,
licence and attribution.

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

English names are read from a separate KB: the proving files plus
`domainEnglishFormat.kif` (`--name-files`), which slows every proof.

`.cargo/config.toml` copies the compile-time settings sigma-rs keeps in its
own `.cargo/config.toml`; keep it in step with the sigma-rs tag in
`crates/ddx-compile/Cargo.toml`.

## Licence

Code: GPL-3.0 (`LICENSE`). Case files keep the licence of their source,
stated in each file; see `corpus/README.md`.
