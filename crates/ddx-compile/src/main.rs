//! `ddx-compile`: build the findings matrix from SUMO, prove the
//! patient-level reading of selected rows, and report coverage against the
//! case corpus. Research use only.

mod coverage;
mod extract;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use ddx_engine::matrix::{
    baseline_hypothesis, control_query, generalize_routes, inherit, patient_query, Basis, Matrix,
    PatientQuery, ProofSummary, MATRIX_VERSION,
};
use sigmakee_rs_sdk::prover::external::backends::VampireRunner;
use sigmakee_rs_sdk::prover::{ExternalOpts, Prover};
use sigmakee_rs_sdk::{ExternalProverLayer, Session, Source};

/// SUMO files loaded when `--files` is not given.
const DEFAULT_FILES: &[&str] = &[
    "Merge.kif",
    "Mid-level-ontology.kif",
    "Anatomy.kif",
    "Muscles.kif",
    "arteries.kif",
    "emotion.kif",
    "Elements&Molecules.kif",
    "VirusProteinAndCellPart.kif",
    "Animals.kif",
    "Food.kif",
    "WMD.kif",
    "Medicine.kif",
    "MedicalConditions.kif",
    "Pharmacology.kif",
];

/// Files added to `--files` to form the names KB when `--name-files` is not
/// given. They are kept out of the proving KB: they add no medical content
/// and slow every proof.
const NAME_ONLY_FILES: &[&str] = &["domainEnglishFormat.kif"];

const USAGE: &str = "usage: ddx-compile --sumo DIR [--files A.kif,B.kif]
       [--name-files A.kif,B.kif] [--out matrix.json]
       [--prove none|inherited|all] [--prove-limit N] [--timeout SECS]
       [--baseline-timeout SECS]
       [--vampire PATH] [--corpus DIR] [--report report.md]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProveMode {
    None,
    Inherited,
    All,
}

#[derive(Debug)]
struct Args {
    sumo: PathBuf,
    files: Vec<String>,
    name_files: Vec<String>,
    out: PathBuf,
    prove: ProveMode,
    prove_limit: usize,
    timeout: u64,
    baseline_timeout: u64,
    vampire: PathBuf,
    corpus: Option<PathBuf>,
    report: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        sumo: PathBuf::new(),
        files: DEFAULT_FILES.iter().map(|s| s.to_string()).collect(),
        name_files: Vec::new(),
        out: PathBuf::from("build/matrix.json"),
        prove: ProveMode::Inherited,
        prove_limit: usize::MAX,
        timeout: 20,
        baseline_timeout: 5,
        vampire: PathBuf::from("vampire"),
        corpus: None,
        report: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--sumo" => args.sumo = value()?.into(),
            "--files" => args.files = value()?.split(',').map(str::to_string).collect(),
            "--name-files" => args.name_files = value()?.split(',').map(str::to_string).collect(),
            "--out" => args.out = value()?.into(),
            "--prove" => {
                args.prove = match value()?.as_str() {
                    "none" => ProveMode::None,
                    "inherited" => ProveMode::Inherited,
                    "all" => ProveMode::All,
                    other => return Err(format!("unknown --prove mode {other:?}")),
                }
            }
            "--prove-limit" => {
                args.prove_limit = value()?
                    .parse()
                    .map_err(|e| format!("--prove-limit: {e}"))?
            }
            "--timeout" => {
                args.timeout = value()?.parse().map_err(|e| format!("--timeout: {e}"))?
            }
            "--baseline-timeout" => {
                args.baseline_timeout = value()?
                    .parse()
                    .map_err(|e| format!("--baseline-timeout: {e}"))?
            }
            "--vampire" => args.vampire = value()?.into(),
            "--corpus" => args.corpus = Some(value()?.into()),
            "--report" => args.report = Some(value()?.into()),
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
        }
    }
    if args.sumo.as_os_str().is_empty() {
        return Err(USAGE.to_string());
    }
    if args.name_files.is_empty() {
        args.name_files = args.files.clone();
        args.name_files
            .extend(NAME_ONLY_FILES.iter().map(|s| s.to_string()));
    }
    Ok(args)
}

fn sumo_revision(dir: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Prove `query.conjecture` from the KB plus `query.hypothesis`.
fn prove(
    session: &mut Session<ExternalProverLayer>,
    query: PatientQuery,
    opts: &ExternalOpts,
) -> ProofSummary {
    let t = Instant::now();
    let result = session
        .tell(&query.hypothesis)
        .and_then(|open| open.ask(&query.conjecture, Some(opts.clone())));
    let millis = t.elapsed().as_millis() as u64;
    match result {
        Ok(result) => ProofSummary {
            hypothesis: query.hypothesis,
            conjecture: query.conjecture,
            status: format!("{:?}", result.status),
            baseline: None,
            millis,
            steps: result
                .proof_kif
                .iter()
                .map(|s| format!("[{}] {}", s.rule, s.formula))
                .collect(),
        },
        Err(errs) => ProofSummary {
            hypothesis: query.hypothesis,
            conjecture: query.conjecture,
            status: format!(
                "Error: {}",
                errs.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            baseline: None,
            millis,
            steps: vec![],
        },
    }
}

/// A session over `files` in `args.sumo`.
fn load(args: &Args, name: &str, files: &[String]) -> Session<ExternalProverLayer> {
    let prover = Prover::VampireSubprocess(VampireRunner {
        vampire_path: args.vampire.clone(),
        tptp_dump_path: None,
        portfolio: false,
    });
    let mut session = Session::<ExternalProverLayer>::new(name.to_string(), prover);
    let paths: Vec<PathBuf> = files.iter().map(|f| args.sumo.join(f)).collect();
    let started = Instant::now();
    let errors = session.ingest(Source::Local(paths));
    let serious = errors.iter().filter(|e| e.is_err()).count();
    eprintln!(
        "{name}: loaded {} files in {:.1}s ({} diagnostics, {} errors)",
        files.len(),
        started.elapsed().as_secs_f64(),
        errors.len(),
        serious
    );
    session
}

fn run(args: Args) -> Result<(), String> {
    // sigma-rs v2.4.5 finds no `termFormat` facts in the second session of a
    // process, so the names KB must be loaded first.
    let names = extract::names(load(&args, "names", &args.name_files).kb());
    let mut session = load(&args, "ddx-compile", &args.files);
    let kb = session.kb();
    let facts = extract::extract(kb, names);
    let mut rows = facts.direct;
    let inherited = inherit(&facts.conditions, &rows);
    let routes = generalize_routes(&rows, &facts.parents, &facts.route_rule);
    eprintln!(
        "{} conditions; {} direct, {} inherited, {} rule rows",
        facts.conditions.len(),
        rows.len(),
        inherited.len(),
        routes.len()
    );
    rows.extend(inherited);
    rows.extend(routes);

    if args.prove != ProveMode::None {
        let opts = ExternalOpts {
            timeout_secs: args.timeout,
            ..ExternalOpts::default()
        };
        let targets: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                patient_query(r).is_some()
                    && (args.prove == ProveMode::All || matches!(r.basis, Basis::Inherited { .. }))
            })
            .map(|(i, _)| i)
            .take(args.prove_limit)
            .collect();
        if let Some(first) = targets.first() {
            let control = prove(&mut session, control_query(&rows[*first].condition), &opts);
            eprintln!("control query: {}", control.status);
            if control.status == "Proved" {
                return Err(format!(
                    "the control query {} was proved from {}; proofs from this setup cannot be trusted",
                    control.conjecture, control.hypothesis
                ));
            }
        }
        let baseline_opts = ExternalOpts {
            timeout_secs: args.baseline_timeout,
            ..opts.clone()
        };
        let mut baselines: std::collections::HashMap<String, String> = Default::default();
        eprintln!("proving {} rows", targets.len());
        for (n, i) in targets.iter().enumerate() {
            let Some(query) = patient_query(&rows[*i]) else {
                continue;
            };
            let mut summary = prove(&mut session, query, &opts);
            if summary.status == "Proved" {
                let base = match baselines.get(&summary.conjecture) {
                    Some(b) => b.clone(),
                    None => {
                        let q = PatientQuery {
                            hypothesis: baseline_hypothesis(),
                            conjecture: summary.conjecture.clone(),
                        };
                        let b = prove(&mut session, q, &baseline_opts).status;
                        baselines.insert(summary.conjecture.clone(), b.clone());
                        b
                    }
                };
                summary.baseline = Some(base);
            }
            eprintln!(
                "[{}/{}] {} {} {}: {} ({} ms){}",
                n + 1,
                targets.len(),
                rows[*i].condition,
                rows[*i].relation,
                rows[*i].value,
                summary.status,
                summary.millis,
                summary
                    .baseline
                    .as_ref()
                    .map(|b| format!(", baseline {b}"))
                    .unwrap_or_default()
            );
            rows[*i].proof = Some(summary);
        }
    }

    let matrix = Matrix {
        matrix_version: MATRIX_VERSION,
        sumo_revision: sumo_revision(&args.sumo),
        files: args.files.clone(),
        conditions: facts.conditions,
        rows,
    };
    if let Some(parent) = args.out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(&matrix).map_err(|e| e.to_string())?;
    std::fs::write(&args.out, json + "\n").map_err(|e| format!("{}: {e}", args.out.display()))?;
    eprintln!("wrote {}", args.out.display());

    if let (Some(corpus), Some(report)) = (&args.corpus, &args.report) {
        let text = coverage::report(&matrix, &facts.names, corpus)?;
        std::fs::write(report, text).map_err(|e| format!("{}: {e}", report.display()))?;
        eprintln!("wrote {}", report.display());
    }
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
