//! `ddx-eval`: rank every corpus case against the findings matrix and
//! report diagnostic accuracy. Research use only.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ddx_engine::case::{Case, FindingStatus};
use ddx_engine::drugs::{check, DrugNote};
use ddx_engine::exclude::{case_query, exclusion_query, verdict, Verdict};
use ddx_engine::extract::{extract, named_terms, Lexicon};
use ddx_engine::facts::Observation;
use ddx_engine::matrix::{ancestors, control_query, Basis, Matrix, MATRIX_VERSION};
use ddx_engine::prover::{load, opts, prove};
use ddx_engine::score::{rank, rank_of, Model, Ranked, Reason, RowSet};
use serde::Serialize;

const USAGE: &str = "usage: ddx-eval [--matrix build/matrix.json] [--corpus corpus]
       [--out build/eval] [--limit N]
       [--exclude-top N --sumo DIR [--vampire PATH] [--timeout SECS]]";

/// Ranks reported as top-k accuracy.
const TOP_K: [usize; 3] = [1, 5, 10];
/// Candidates shown in each case report.
const SHOWN: usize = 5;

struct Args {
    matrix: PathBuf,
    corpus: PathBuf,
    out: PathBuf,
    limit: usize,
    exclude_top: usize,
    sumo: Option<PathBuf>,
    vampire: PathBuf,
    timeout: u64,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        matrix: "build/matrix.json".into(),
        corpus: "corpus".into(),
        out: "build/eval".into(),
        limit: usize::MAX,
        exclude_top: 0,
        sumo: None,
        vampire: "vampire".into(),
        timeout: 10,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        let number = |v: String| v.parse().map_err(|e| format!("{flag}: {e}"));
        match flag.as_str() {
            "--matrix" => args.matrix = value()?.into(),
            "--corpus" => args.corpus = value()?.into(),
            "--out" => args.out = value()?.into(),
            "--limit" => args.limit = number(value()?)? as usize,
            "--exclude-top" => args.exclude_top = number(value()?)? as usize,
            "--sumo" => args.sumo = Some(value()?.into()),
            "--vampire" => args.vampire = value()?.into(),
            "--timeout" => args.timeout = number(value()?)?,
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
        }
    }
    if args.exclude_top > 0 && args.sumo.is_none() {
        return Err(format!("--exclude-top needs --sumo\n{USAGE}"));
    }
    Ok(args)
}

/// The result for one case.
#[derive(Debug, Serialize)]
struct CaseResult {
    id: String,
    diagnosis: Vec<String>,
    /// The ICD-10 chapter letter of the diagnosis, from the case's codes.
    chapter: Option<char>,
    /// `encoded` when the case file lists findings, else `lexical`.
    method: &'static str,
    present: usize,
    absent: usize,
    in_matrix: bool,
    /// Per row set: rank of the diagnosis, and of the diagnosis or a
    /// `subAttribute` ancestor or descendant.
    ranks: BTreeMap<&'static str, Option<usize>>,
    related_ranks: BTreeMap<&'static str, Option<usize>>,
    candidates: BTreeMap<&'static str, usize>,
    /// Exclusion verdicts for the top candidates of the `all` ranking.
    exclusions: Vec<(String, Verdict)>,
    /// Rank in the `all` ranking once excluded candidates are removed.
    rank_after_exclusion: Option<usize>,
    /// The drugs the presentation names, and what the medication check
    /// found that explains a finding or warns of an interaction.
    drugs: Vec<String>,
    drug_notes: Vec<DrugNote>,
}

/// The ICD-10 chapter letter of a set of codes: the first letter of the
/// lowest code, as a case's diagnosis may carry several.
fn chapter_of(codes: &[String]) -> Option<char> {
    codes
        .iter()
        .filter_map(|c| c.chars().next())
        .filter(char::is_ascii_uppercase)
        .min()
}

/// Rank measures for the `all` row set over each ICD-10 chapter.
fn chapter_table(w: &mut String, results: &[CaseResult]) {
    let mut by: BTreeMap<String, Vec<&CaseResult>> = BTreeMap::new();
    for r in results {
        let key = r.chapter.map_or("?".to_string(), |c| c.to_string());
        by.entry(key).or_default().push(r);
    }
    let _ = writeln!(
        w,
        "\n## By ICD-10 chapter (all rows)\n\n| Chapter | Cases | Top-1 | Top-5 | Top-10 | MRR | Never ranked |\n|---|---|---|---|---|---|---|"
    );
    for (chapter, rs) in &by {
        let n = rs.len();
        let ranks: Vec<Option<usize>> = rs.iter().map(|r| r.ranks["all"]).collect();
        let (top, mrr) = summary(&ranks);
        let never = ranks.iter().filter(|r| r.is_none()).count();
        let _ = writeln!(
            w,
            "| {chapter} | {n} | {} | {} | {} | {mrr:.3} | {} |",
            pct(top[0], n),
            pct(top[1], n),
            pct(top[2], n),
            pct(never, n)
        );
    }
}

/// The diagnosis terms, their `subAttribute` ancestors and descendants.
fn related(targets: &[String], parents: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut out: BTreeSet<String> = targets.iter().cloned().collect();
    for t in targets {
        out.extend(ancestors(t, parents));
    }
    for c in parents.keys() {
        if ancestors(c, parents).iter().any(|a| targets.contains(a)) {
            out.insert(c.clone());
        }
    }
    out.into_iter().collect()
}

fn label<'a>(matrix: &'a Matrix, term: &'a str) -> &'a str {
    matrix
        .labels
        .get(term)
        .and_then(|n| n.first())
        .map(String::as_str)
        .unwrap_or(term)
}

fn row_basis(matrix: &Matrix, row: usize) -> String {
    let r = &matrix.rows[row];
    let basis = match &r.basis {
        Basis::Direct { file, .. } => format!("stated in {file}"),
        Basis::Inherited { from } => format!("inherited from {from}"),
        Basis::Rule { from, .. } => format!("by rule from {from}"),
    };
    let relation = match &r.band {
        Some(band) => format!("{} {band}", r.relation),
        None => r.relation.clone(),
    };
    match &r.proof {
        Some(p) => format!("{relation} {basis}; proof {}", p.status),
        None => format!("{relation} {basis}"),
    }
}

fn case_report(
    case: &Case,
    observations: &[Observation],
    sentences: &HashMap<String, String>,
    ranked: &[Ranked],
    result: &CaseResult,
    matrix: &Matrix,
) -> String {
    let mut w = String::new();
    let _ = writeln!(w, "# {}\n", case.id);
    let _ = writeln!(
        w,
        "Research use only. Source: {} ({}).\n",
        case.source.url, case.license.attribution
    );
    let _ = writeln!(
        w,
        "Final diagnosis: {} (`{}`)\n",
        case.final_diagnosis.stated,
        case.final_diagnosis.sumo.join("`, `")
    );
    let _ = writeln!(w, "## Facts ({})\n", result.method);
    for o in observations {
        let status = match o.status {
            FindingStatus::Present => "present",
            FindingStatus::Absent => "absent",
        };
        let _ = writeln!(w, "- {status}: `{}`", o.fact.kif());
        if let Some(s) = sentences.get(&o.fact.kif()) {
            let _ = writeln!(w, "  - \"{s}\"");
        }
    }
    if !result.drugs.is_empty() {
        let _ = writeln!(w, "\n## Medication check\n");
        let _ = writeln!(w, "Drugs named: {}.\n", result.drugs.join(", "));
        if result.drug_notes.is_empty() {
            let _ = writeln!(
                w,
                "No adverse effect matches a finding, and no interaction is known."
            );
        }
        for n in &result.drug_notes {
            let line = match n {
                DrugNote::AdverseEffect {
                    drug, via, effect, ..
                } => {
                    format!("{effect} is an adverse effect of {drug} (stated of `{via}`): a drug-induced alternative")
                }
                DrugNote::Contraindicated { drug, other } => {
                    format!("{drug} and {other} are contraindicated together")
                }
                DrugNote::SharedEnzyme {
                    inhibitor,
                    drug,
                    enzyme,
                } => {
                    format!("{inhibitor} inhibits {enzyme}, which metabolizes {drug}")
                }
            };
            let _ = writeln!(w, "- {line}");
        }
    }
    let _ = writeln!(w, "\n## Top candidates (all rows)\n");
    let rank = |c: &str| ranked.iter().position(|r| r.condition == c);
    let mut shown: Vec<&Ranked> = ranked.iter().take(SHOWN).collect();
    for d in &case.final_diagnosis.sumo {
        if let Some(i) = rank(d).filter(|i| *i >= SHOWN) {
            shown.push(&ranked[i]);
        }
    }
    for r in shown {
        let pos = rank(&r.condition).map_or(0, |i| i + 1);
        let mark = if case.final_diagnosis.sumo.contains(&r.condition) {
            " (final diagnosis)"
        } else {
            ""
        };
        let _ = writeln!(
            w,
            "### {pos}. {} `{}`{mark}: {:.2}\n",
            label(matrix, &r.condition),
            r.condition,
            r.score
        );
        if let Some((_, v)) = result.exclusions.iter().find(|(c, _)| *c == r.condition) {
            let _ = writeln!(w, "Exclusion check: {v:?}\n");
        }
        let _ = writeln!(w, "| Weight | Fact | Why | Matrix row |\n|---|---|---|---|");
        for t in &r.terms {
            let why = match &t.reason {
                Reason::Observed(FindingStatus::Present) => "observed",
                Reason::Observed(FindingStatus::Absent) => "ruled out",
                Reason::Unmentioned => "not mentioned",
            };
            let row = t.row.map(|i| row_basis(matrix, i)).unwrap_or_default();
            let _ = writeln!(w, "| {:+.2} | `{}` | {why} | {row} |", t.weight, t.fact);
        }
        let _ = writeln!(w);
    }
    w
}

/// One row of the rank table.
struct RankLine {
    name: String,
    mean_candidates: f64,
    ranks: Vec<Option<usize>>,
    /// Ranks counting related conditions, when measured.
    related: Option<Vec<Option<usize>>>,
}

/// Top-k and reciprocal-rank summary of some ranks.
fn summary(ranks: &[Option<usize>]) -> (Vec<usize>, f64) {
    let top = TOP_K
        .iter()
        .map(|k| ranks.iter().filter(|r| r.is_some_and(|r| r <= *k)).count())
        .collect();
    let mrr = ranks
        .iter()
        .map(|r| r.map_or(0.0, |r| 1.0 / r as f64))
        .sum::<f64>()
        / ranks.len().max(1) as f64;
    (top, mrr)
}

fn pct(n: usize, of: usize) -> String {
    format!("{n} ({:.0}%)", 100.0 * n as f64 / of.max(1) as f64)
}

fn metrics_report(results: &[CaseResult], matrix: &Matrix, lexicon: &Lexicon) -> String {
    let n = results.len();
    let mut w = String::new();
    let _ = writeln!(w, "# Diagnostic accuracy\n");
    let _ = writeln!(
        w,
        "Research use only. {} cases; matrix from SUMO `{}`; {} names in the lexicon.\n",
        n,
        matrix.sumo_revision.as_deref().unwrap_or("unknown"),
        lexicon.len()
    );
    let in_matrix = results.iter().filter(|r| r.in_matrix).count();
    let lexical = results.iter().filter(|r| r.method == "lexical").count();
    let no_facts = results.iter().filter(|r| r.present == 0).count();
    let present: usize = results.iter().map(|r| r.present).sum();
    let absent: usize = results.iter().map(|r| r.absent).sum();
    let _ = writeln!(w, "| Measure | Value |\n|---|---|");
    let _ = writeln!(
        w,
        "| Diagnosis is a matrix condition | {} |",
        pct(in_matrix, n)
    );
    let _ = writeln!(w, "| Facts extracted lexically | {} |", pct(lexical, n));
    let _ = writeln!(w, "| Cases with no present fact | {} |", pct(no_facts, n));
    let _ = writeln!(
        w,
        "| Facts per case, present / absent | {:.1} / {:.1} |",
        present as f64 / n.max(1) as f64,
        absent as f64 / n.max(1) as f64
    );

    let _ = writeln!(
        w,
        "\n## Rank of the final diagnosis\n\nA candidate tied with the diagnosis counts as ranked ahead of it. \
         \"Related\" also accepts a `subAttribute` ancestor or descendant.\n"
    );
    let _ = writeln!(
        w,
        "| Rows | Mean candidates | Top-1 | Top-5 | Top-10 | MRR | Related top-1 | Related top-5 | Related top-10 |\n|---|---|---|---|---|---|---|---|---|"
    );
    let mut lines: Vec<RankLine> = RowSet::ALL
        .iter()
        .map(|rs| {
            let name = rs.name();
            RankLine {
                name: name.to_string(),
                mean_candidates: results.iter().map(|r| r.candidates[name]).sum::<usize>() as f64
                    / n.max(1) as f64,
                ranks: results.iter().map(|r| r.ranks[name]).collect(),
                related: Some(results.iter().map(|r| r.related_ranks[name]).collect()),
            }
        })
        .collect();
    if results.iter().any(|r| !r.exclusions.is_empty()) {
        let mean_candidates = lines.last().map_or(0.0, |l| l.mean_candidates);
        lines.push(RankLine {
            name: "all, after exclusion".into(),
            mean_candidates,
            ranks: results.iter().map(|r| r.rank_after_exclusion).collect(),
            related: None,
        });
    }
    for line in &lines {
        let (top, mrr) = summary(&line.ranks);
        let related = line.related.as_deref().map(summary);
        let cells = |top: &[usize]| top.iter().map(|x| pct(*x, n)).collect::<Vec<_>>();
        let related = related.map_or(vec!["-".to_string(); TOP_K.len()], |(t, _)| cells(&t));
        let _ = writeln!(
            w,
            "| {} | {:.1} | {} | {mrr:.3} | {} |",
            line.name,
            line.mean_candidates,
            cells(&top).join(" | "),
            related.join(" | ")
        );
    }

    chapter_table(&mut w, results);

    let with_drugs = results.iter().filter(|r| !r.drugs.is_empty()).count();
    let explained = results
        .iter()
        .filter(|r| {
            r.drug_notes
                .iter()
                .any(|d| matches!(d, DrugNote::AdverseEffect { .. }))
        })
        .count();
    let interacting = results
        .iter()
        .filter(|r| {
            r.drug_notes
                .iter()
                .any(|d| !matches!(d, DrugNote::AdverseEffect { .. }))
        })
        .count();
    let _ = writeln!(w, "\n## Medication check\n");
    let _ = writeln!(w, "| Measure | Cases |\n|---|---|");
    let _ = writeln!(
        w,
        "| A drug SUMO has facts about is named | {} |",
        pct(with_drugs, n)
    );
    let _ = writeln!(
        w,
        "| ... with a drug-induced alternative for a finding | {} |",
        pct(explained, n)
    );
    let _ = writeln!(
        w,
        "| ... with an interaction between named drugs | {} |",
        pct(interacting, n)
    );
    let _ = writeln!(
        w,
        "\nThe matrix holds {} drug facts over {} drug terms.",
        matrix.drug_facts.len(),
        matrix.drug_classes.len()
    );

    let checked: Vec<&(String, Verdict)> = results.iter().flat_map(|r| &r.exclusions).collect();
    if !checked.is_empty() {
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for (_, v) in &checked {
            *by.entry(format!("{v:?}")).or_default() += 1;
        }
        let wrongly = results
            .iter()
            .filter(|r| {
                r.exclusions
                    .iter()
                    .any(|(c, v)| *v == Verdict::Excluded && r.diagnosis.contains(c))
            })
            .count();
        let _ = writeln!(w, "\n## Exclusion checks\n");
        let _ = writeln!(w, "| Verdict | Candidates |\n|---|---|");
        for (v, k) in by {
            let _ = writeln!(w, "| {v} | {k} |");
        }
        let _ = writeln!(w, "\nCases whose final diagnosis was excluded: {wrongly}.");
    }

    let mut misses: BTreeMap<&str, usize> = BTreeMap::new();
    for r in results.iter().filter(|r| r.ranks["all"].is_none()) {
        for d in &r.diagnosis {
            *misses.entry(d.as_str()).or_default() += 1;
        }
    }
    let _ = writeln!(
        w,
        "\n## Diagnoses never ranked (all rows)\n\nNo extracted fact matches a row of the condition.\n"
    );
    let _ = writeln!(w, "| Condition | Cases |\n|---|---|");
    let mut misses: Vec<_> = misses.into_iter().collect();
    misses.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (c, k) in misses {
        let _ = writeln!(w, "| {c} | {k} |");
    }
    w
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn run(args: Args) -> Result<(), String> {
    let text = std::fs::read_to_string(&args.matrix)
        .map_err(|e| format!("{}: {e}", args.matrix.display()))?;
    let matrix: Matrix = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if matrix.matrix_version != MATRIX_VERSION {
        return Err(format!(
            "{} is matrix version {}, this build reads {MATRIX_VERSION}; rebuild it with ddx-compile",
            args.matrix.display(),
            matrix.matrix_version
        ));
    }
    let lexicon = Lexicon::from_matrix(&matrix);
    let models: Vec<Model> = RowSet::ALL
        .iter()
        .map(|rs| Model::new(&matrix, *rs))
        .collect();
    let parents: BTreeMap<String, Vec<String>> = matrix
        .conditions
        .iter()
        .map(|c| (c.term.clone(), c.parents.clone()))
        .collect();
    let known: BTreeSet<&str> = matrix.conditions.iter().map(|c| c.term.as_str()).collect();
    let drug_names: BTreeMap<String, Vec<String>> = matrix
        .drug_classes
        .keys()
        .filter_map(|t| Some((t.clone(), matrix.labels.get(t)?.clone())))
        .collect();
    let cases = Case::load_corpus(&args.corpus).map_err(|e| e.to_string())?;

    let mut session = match &args.sumo {
        Some(sumo) if args.exclude_top > 0 => {
            Some(load("ddx-eval", sumo, &matrix.files, &args.vampire))
        }
        _ => None,
    };
    let prove_opts = opts(args.timeout);
    let mut condition_alone: HashMap<String, String> = HashMap::new();

    let mut results = Vec::new();
    for (n, case) in cases.iter().take(args.limit).enumerate() {
        let (method, findings) = if case.findings.is_empty() {
            ("lexical", extract(&case.presentation, &lexicon))
        } else {
            ("encoded", case.findings.clone())
        };
        let observations: Vec<Observation> = findings
            .iter()
            .filter_map(Observation::of_finding)
            .collect();
        let sentences: HashMap<String, String> = findings
            .iter()
            .filter_map(|f| Some((f.kif.clone(), f.sentence.clone()?)))
            .collect();
        let targets = &case.final_diagnosis.sumo;
        let near = related(targets, &parents);
        let mut result = CaseResult {
            id: case.id.clone(),
            diagnosis: targets.clone(),
            chapter: chapter_of(&case.final_diagnosis.icd10),
            method,
            present: observations
                .iter()
                .filter(|o| o.status == FindingStatus::Present)
                .count(),
            absent: observations
                .iter()
                .filter(|o| o.status == FindingStatus::Absent)
                .count(),
            in_matrix: targets.iter().any(|t| known.contains(t.as_str())),
            ranks: BTreeMap::new(),
            related_ranks: BTreeMap::new(),
            candidates: BTreeMap::new(),
            exclusions: vec![],
            rank_after_exclusion: None,
            drugs: vec![],
            drug_notes: vec![],
        };
        let drugs = named_terms(&case.presentation, &drug_names);
        result.drug_notes = check(&matrix, &drugs, &observations)
            .into_iter()
            .filter(DrugNote::is_pertinent)
            .collect();
        result.drugs = drugs.into_iter().collect();
        let mut all = Vec::new();
        for model in &models {
            let ranked = rank(model, &observations);
            let name = model.rows.name();
            result.ranks.insert(name, rank_of(&ranked, targets));
            result.related_ranks.insert(name, rank_of(&ranked, &near));
            result.candidates.insert(name, ranked.len());
            if model.rows == RowSet::All {
                all = ranked;
            }
        }

        if let Some(session) = session.as_mut() {
            let case_alone = prove(session, case_query(&observations), &prove_opts).status;
            for r in all.iter().take(args.exclude_top) {
                let alone = condition_alone
                    .entry(r.condition.clone())
                    .or_insert_with(|| {
                        prove(session, control_query(&r.condition), &prove_opts).status
                    })
                    .clone();
                let together = if case_alone == "Proved" || alone == "Proved" {
                    String::new()
                } else {
                    prove(
                        session,
                        exclusion_query(&observations, &r.condition),
                        &prove_opts,
                    )
                    .status
                };
                result
                    .exclusions
                    .push((r.condition.clone(), verdict(&case_alone, &alone, &together)));
            }
            let kept: Vec<Ranked> = all
                .iter()
                .filter(|r| {
                    !result
                        .exclusions
                        .iter()
                        .any(|(c, v)| *c == r.condition && *v == Verdict::Excluded)
                })
                .cloned()
                .collect();
            result.rank_after_exclusion = rank_of(&kept, targets);
        }

        eprintln!(
            "[{}/{}] {} {}: {} facts, rank {}",
            n + 1,
            cases.len().min(args.limit),
            case.id,
            targets.join(","),
            observations.len(),
            result.ranks["all"].map_or("-".to_string(), |r| r.to_string())
        );
        let file = case.id.replace(':', "-") + ".md";
        write(
            &args.out.join("cases").join(file),
            &case_report(case, &observations, &sentences, &all, &result, &matrix),
        )?;
        results.push(result);
    }

    write(
        &args.out.join("metrics.md"),
        &metrics_report(&results, &matrix, &lexicon),
    )?;
    write(
        &args.out.join("results.json"),
        &(serde_json::to_string_pretty(&results).map_err(|e| e.to_string())? + "\n"),
    )?;
    eprintln!("wrote {}", args.out.join("metrics.md").display());
    Ok(())
}

fn main() -> ExitCode {
    match parse_args().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_includes_ancestors_and_descendants() {
        let parents = BTreeMap::from([
            (
                "AcuteBronchitis".to_string(),
                vec!["Bronchitis".to_string()],
            ),
            ("Bronchitis".to_string(), vec!["LungDisease".to_string()]),
            ("LungDisease".to_string(), vec![]),
            ("Cholera".to_string(), vec![]),
        ]);
        let r = related(&["Bronchitis".to_string()], &parents);
        assert_eq!(r, ["AcuteBronchitis", "Bronchitis", "LungDisease"]);
        assert_eq!(related(&[], &parents), Vec::<String>::new());
    }

    #[test]
    fn chapters_come_from_the_lowest_code() {
        let codes = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(chapter_of(&codes(&["B20", "A15"])), Some('A'));
        assert_eq!(chapter_of(&codes(&["K35"])), Some('K'));
        assert_eq!(chapter_of(&codes(&[])), None);
        assert_eq!(chapter_of(&codes(&["", "9x"])), None);
    }

    #[test]
    fn summary_counts_top_k_and_mrr() {
        let (top, mrr) = summary(&[Some(1), Some(4), None, Some(20)]);
        assert_eq!(top, [1, 2, 2]);
        assert!((mrr - (1.0 + 0.25 + 0.05) / 4.0).abs() < 1e-12);
        assert_eq!(summary(&[]).0, [0, 0, 0]);
    }
}
