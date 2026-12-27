//! A Markdown report of what the matrix covers, overall and for the
//! conditions the case corpus needs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use ddx_engine::case::Case;
use ddx_engine::matrix::{Basis, Kind, Matrix, Row};

fn basis_label(row: &Row) -> &'static str {
    match row.basis {
        Basis::Direct { .. } => "direct",
        Basis::Inherited { .. } => "inherited",
        Basis::Rule { .. } => "rule",
    }
}

/// Load every case under `dir`, recursively one level (`dir/<source>/*.json`).
fn load_cases(dir: &Path) -> Result<Vec<Case>, String> {
    let mut cases = Vec::new();
    let mut paths = Vec::new();
    for sub in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let sub = sub.map_err(|e| e.to_string())?.path();
        if sub.is_dir() {
            for f in std::fs::read_dir(&sub).map_err(|e| e.to_string())? {
                let f = f.map_err(|e| e.to_string())?.path();
                if f.extension().is_some_and(|e| e == "json") {
                    paths.push(f);
                }
            }
        }
    }
    paths.sort();
    for p in paths {
        cases.push(Case::load(&p).map_err(|e| format!("{}: {e}", p.display()))?);
    }
    Ok(cases)
}

/// Whether any English name of `term` occurs in `text` (case-insensitive).
pub fn named_in(term: &str, names: &BTreeMap<String, Vec<String>>, text: &str) -> bool {
    names
        .get(term)
        .into_iter()
        .flatten()
        .filter(|n| n.len() >= 4)
        .any(|n| text.contains(&n.to_lowercase()))
}

/// Build the report.
pub fn report(
    matrix: &Matrix,
    names: &BTreeMap<String, Vec<String>>,
    corpus: &Path,
) -> Result<String, String> {
    let mut out = String::new();
    let w = &mut out;
    let _ = writeln!(w, "# Findings matrix coverage\n");
    let _ = writeln!(
        w,
        "SUMO revision `{}`; {} conditions; {} rows.\n",
        matrix.sumo_revision.as_deref().unwrap_or("unknown"),
        matrix.conditions.len(),
        matrix.rows.len()
    );

    let mut by_kind: BTreeMap<Kind, BTreeMap<&str, usize>> = BTreeMap::new();
    for r in &matrix.rows {
        *by_kind
            .entry(r.kind)
            .or_default()
            .entry(basis_label(r))
            .or_default() += 1;
    }
    let _ = writeln!(w, "## Rows by kind\n");
    let _ = writeln!(w, "| Kind | Direct | Inherited | Rule |\n|---|---|---|---|");
    for (kind, m) in &by_kind {
        let g = |k: &str| m.get(k).copied().unwrap_or(0);
        let _ = writeln!(
            w,
            "| {kind:?} | {} | {} | {} |",
            g("direct"),
            g("inherited"),
            g("rule")
        );
    }

    let mut proofs: BTreeMap<(&str, Kind, String), usize> = BTreeMap::new();
    for r in &matrix.rows {
        if let Some(p) = &r.proof {
            let mut status = p.status.split(':').next().unwrap_or("").to_string();
            if status == "Proved" {
                status = if p.baseline.as_deref() == Some("Proved") {
                    "Proved, but also for any human (trivial)".into()
                } else {
                    "Proved, depends on the condition".into()
                };
            }
            *proofs.entry((basis_label(r), r.kind, status)).or_default() += 1;
        }
    }
    if !proofs.is_empty() {
        let _ = writeln!(w, "\n## Patient-level proofs\n");
        let _ = writeln!(w, "| Basis | Kind | Status | Rows |\n|---|---|---|---|");
        for ((basis, kind, status), n) in &proofs {
            let _ = writeln!(w, "| {basis} | {kind:?} | {status} | {n} |");
        }
    }

    let with_findings: BTreeSet<&str> = matrix
        .rows
        .iter()
        .filter(|r| r.kind == Kind::Finding)
        .map(|r| r.condition.as_str())
        .collect();
    let with_direct_findings: BTreeSet<&str> = matrix
        .rows
        .iter()
        .filter(|r| r.kind == Kind::Finding && matches!(r.basis, Basis::Direct { .. }))
        .map(|r| r.condition.as_str())
        .collect();
    let coded: Vec<_> = matrix
        .conditions
        .iter()
        .filter(|c| !c.icd10.is_empty())
        .collect();
    let _ = writeln!(w, "\n## Conditions with ICD-10 codes\n");
    let _ = writeln!(
        w,
        "| Chapter | Conditions | With a direct finding | With any finding |\n|---|---|---|---|"
    );
    let mut chapters: BTreeMap<char, (usize, usize, usize)> = BTreeMap::new();
    for c in &coded {
        let ch = c
            .icd10
            .iter()
            .filter_map(|code| code.chars().next())
            .min()
            .unwrap_or('?');
        let e = chapters.entry(ch).or_default();
        e.0 += 1;
        e.1 += usize::from(with_direct_findings.contains(c.term.as_str()));
        e.2 += usize::from(with_findings.contains(c.term.as_str()));
    }
    for (ch, (n, d, a)) in &chapters {
        let _ = writeln!(w, "| {ch} | {n} | {d} | {a} |");
    }

    let cases = load_cases(corpus)?;
    let known: BTreeSet<&str> = matrix.conditions.iter().map(|c| c.term.as_str()).collect();
    let mut no_findings: BTreeMap<String, usize> = BTreeMap::new();
    let (mut in_matrix, mut with_any, mut matched_total, mut stated_total) = (0, 0, 0, 0);
    let mut cases_matched = 0;
    for case in &cases {
        let text = case.presentation.join(" ").to_lowercase();
        for term in &case.final_diagnosis.sumo {
            in_matrix += usize::from(known.contains(term.as_str()));
            let findings: Vec<&Row> = matrix
                .rows_for(term)
                .filter(|r| r.kind == Kind::Finding)
                .collect();
            if findings.is_empty() {
                *no_findings.entry(term.clone()).or_default() += 1;
                continue;
            }
            with_any += 1;
            stated_total += findings.len();
            let matched = findings
                .iter()
                .filter(|r| named_in(&r.value, names, &text))
                .count();
            matched_total += matched;
            cases_matched += usize::from(matched > 0);
        }
    }
    let _ = writeln!(w, "\n## Case corpus\n");
    let _ = writeln!(w, "| Measure | Value |\n|---|---|");
    let _ = writeln!(w, "| Cases | {} |", cases.len());
    let _ = writeln!(w, "| Diagnosis is a matrix condition | {in_matrix} |");
    let _ = writeln!(w, "| Diagnosis has at least one finding row | {with_any} |");
    let _ = writeln!(w, "| Finding rows for those diagnoses | {stated_total} |");
    let _ = writeln!(
        w,
        "| ... whose name appears in the presentation | {matched_total} |"
    );
    let _ = writeln!(
        w,
        "| Cases with at least one such match | {cases_matched} |"
    );
    let _ = writeln!(w, "\n### Corpus diagnoses with no finding rows\n");
    let _ = writeln!(w, "| Condition | Cases |\n|---|---|");
    let mut missing: Vec<_> = no_findings.into_iter().collect();
    missing.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (term, n) in missing {
        let _ = writeln!(w, "| {term} | {n} |");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_case_insensitively() {
        let names = BTreeMap::from([
            ("Fever".to_string(), vec!["Fever".to_string()]),
            ("Rash".to_string(), vec!["rash".to_string()]),
        ]);
        assert!(named_in("Fever", &names, "she had a high fever"));
        assert!(!named_in("Rash", &names, "no skin findings"));
        assert!(!named_in("Unknown", &names, "anything"));
    }

    #[test]
    fn short_names_are_ignored() {
        let names = BTreeMap::from([("X".to_string(), vec!["ab".to_string()])]);
        assert!(!named_in("X", &names, "ab ab"));
    }
}
