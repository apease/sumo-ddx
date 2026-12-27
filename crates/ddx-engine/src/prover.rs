//! Loading SUMO into a sigma-rs session and running patient-level queries
//! with Vampire. Behind the `prover` feature.

use std::path::Path;
use std::time::Instant;

use sigmakee_rs_sdk::prover::external::backends::VampireRunner;
use sigmakee_rs_sdk::prover::{ExternalOpts, Prover};
use sigmakee_rs_sdk::{ExternalProverLayer, Session, Source};

use crate::matrix::{PatientQuery, ProofSummary};

/// A session over `files` in the SUMO directory `sumo`, proving with the
/// Vampire binary `vampire`. Load diagnostics are summarized on stderr.
pub fn load(
    name: &str,
    sumo: &Path,
    files: &[String],
    vampire: &Path,
) -> Session<ExternalProverLayer> {
    let prover = Prover::VampireSubprocess(VampireRunner {
        vampire_path: vampire.to_path_buf(),
        tptp_dump_path: None,
        portfolio: false,
    });
    let mut session = Session::<ExternalProverLayer>::new(name.to_string(), prover);
    let paths = files.iter().map(|f| sumo.join(f)).collect();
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

/// Prove `query.conjecture` from the KB plus `query.hypothesis`.
pub fn prove(
    session: &mut Session<ExternalProverLayer>,
    query: PatientQuery,
    opts: &ExternalOpts,
) -> ProofSummary {
    let t = Instant::now();
    let result = session
        .tell(&query.hypothesis)
        .and_then(|open| open.ask(&query.conjecture, Some(opts.clone())));
    let millis = t.elapsed().as_millis() as u64;
    let (status, steps) = match result {
        Ok(result) => (
            format!("{:?}", result.status),
            result
                .proof_kif
                .iter()
                .map(|s| format!("[{}] {}", s.rule, s.formula))
                .collect(),
        ),
        Err(errs) => (
            format!(
                "Error: {}",
                errs.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            vec![],
        ),
    };
    ProofSummary {
        hypothesis: query.hypothesis,
        conjecture: query.conjecture,
        status,
        baseline: None,
        millis,
        steps,
    }
}

/// Options for a query with a time limit of `timeout_secs`.
pub fn opts(timeout_secs: u64) -> ExternalOpts {
    ExternalOpts {
        timeout_secs,
        ..ExternalOpts::default()
    }
}
