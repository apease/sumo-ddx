# sumo-ddx

Differential diagnosis over the [SUMO](https://www.ontologyportal.org/)
medical and pharmacology ontologies, using
[sigma-rs](https://github.com/ontologyportal/sigma-rs) for reasoning.

> **Research use only.** This project studies how far a formal ontology and
> automated theorem proving can support diagnostic reasoning. It is not a
> medical device, does not give medical advice, and must not be used to
> diagnose or treat anyone. It accepts no real patient data.

## Status

Phase 0: the case model and the evaluation corpus.

| Path | Content |
|---|---|
| `crates/ddx-engine` | Case model (`case.rs`) and its validation |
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

## Licence

Code: GPL-3.0 (`LICENSE`). Case files keep the licence of their source,
stated in each file; see `corpus/README.md`.
