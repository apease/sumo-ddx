//! Every case file in `corpus/` must load and validate.

use std::path::Path;

use ddx_engine::case::Case;

#[test]
fn corpus_cases_validate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut failures = Vec::new();
    let mut count = 0;
    for dir in ["pmc", "dpdx", "synthetic"] {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json") {
                count += 1;
                if let Err(e) = Case::load(&path) {
                    failures.push(format!("{}: {e}", path.display()));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{count} cases, failures:\n{}",
        failures.join("\n")
    );
}
