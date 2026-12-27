//! Every case file in `corpus/` must load and validate.

use std::path::Path;

use ddx_engine::case::Case;

#[test]
fn corpus_cases_validate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let files = Case::corpus_files(&root).expect("corpus directory");
    let failures: Vec<String> = files
        .iter()
        .filter_map(|p| Case::load(p).err().map(|e| format!("{}: {e}", p.display())))
        .collect();
    assert!(!files.is_empty());
    assert!(
        failures.is_empty(),
        "{} cases, failures:\n{}",
        files.len(),
        failures.join("\n")
    );
}
