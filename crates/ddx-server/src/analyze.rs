//! One analysis of a case presentation, shared by the HTML page and the JSON
//! API: the facts read from it, the ranked candidates with every score term,
//! the next findings to check, and the medication check.

use std::collections::{BTreeMap, BTreeSet};

use ddx_engine::case::FindingStatus;
use ddx_engine::drugs::{check, DrugNote};
use ddx_engine::extract::{extract, named_terms, Lexicon};
use ddx_engine::facts::Observation;
use ddx_engine::matrix::{Basis, Matrix};
use ddx_engine::next::next_questions;
use ddx_engine::score::{rank, Model, Reason, RowSet};
use serde::Serialize;

/// Candidates shown.
pub const SHOWN: usize = 10;
/// Candidates the next-finding choice weighs.
const LEADERS: usize = 5;
/// Next findings suggested.
const QUESTIONS: usize = 5;

/// What the server holds for every request.
pub struct Engine {
    pub matrix: Matrix,
    lexicon: Lexicon,
    model: Model,
    drug_names: BTreeMap<String, Vec<String>>,
}

impl Engine {
    pub fn new(matrix: Matrix) -> Self {
        let lexicon = Lexicon::from_matrix(&matrix);
        let model = Model::new(&matrix, RowSet::All);
        let drug_names = matrix
            .drug_classes
            .keys()
            .filter_map(|t| Some((t.clone(), matrix.labels.get(t)?.clone())))
            .collect();
        Engine {
            matrix,
            lexicon,
            model,
            drug_names,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FactOut {
    pub kif: String,
    pub name: String,
    pub present: bool,
    pub sentence: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RowOut {
    pub relation: String,
    pub band: Option<String>,
    /// Where the row comes from: the file that states it, the condition it is
    /// inherited from, or the rule that derives it.
    pub basis: String,
    pub kif: Option<String>,
    pub proof_status: Option<String>,
    /// What the proof result means for this row (see `ProofVerdict`).
    pub proof_verdict: Option<&'static str>,
    pub proof_steps: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TermOut {
    pub weight: f64,
    pub name: String,
    pub why: &'static str,
    pub row: Option<RowOut>,
}

#[derive(Debug, Serialize)]
pub struct CandidateOut {
    pub condition: String,
    pub name: String,
    pub icd10: Vec<String>,
    pub score: f64,
    pub terms: Vec<TermOut>,
}

#[derive(Debug, Serialize)]
pub struct QuestionOut {
    pub kif: String,
    pub name: String,
    pub p_present: f64,
    pub gain: f64,
}

#[derive(Debug, Serialize)]
pub struct Analysis {
    pub facts: Vec<FactOut>,
    /// How many conditions share at least one present fact.
    pub candidates: usize,
    pub ranked: Vec<CandidateOut>,
    pub questions: Vec<QuestionOut>,
    pub drugs: Vec<String>,
    pub drug_notes: Vec<DrugNote>,
}

fn row_out(matrix: &Matrix, i: usize) -> RowOut {
    let r = &matrix.rows[i];
    let (basis, kif) = match &r.basis {
        Basis::Direct { file, kif } => (format!("stated in {file}"), Some(kif.clone())),
        Basis::Inherited { from } => (format!("inherited from {from}"), None),
        Basis::Rule { rule, from } => (format!("by rule from {from}: {rule}"), None),
    };
    RowOut {
        relation: r.relation.clone(),
        band: r.band.clone(),
        basis,
        kif,
        proof_status: r.proof.as_ref().map(|p| p.status.clone()),
        proof_verdict: r.proof_verdict().map(|v| v.label()),
        proof_steps: r
            .proof
            .as_ref()
            .map(|p| p.steps.clone())
            .unwrap_or_default(),
    }
}

/// Analyze one presentation.
pub fn analyze(engine: &Engine, presentation: &str) -> Analysis {
    let m = &engine.matrix;
    let paragraphs: Vec<String> = presentation
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect();
    let findings: Vec<_> = extract(&paragraphs, &engine.lexicon)
        .into_iter()
        .filter_map(|f| Some((Observation::of_finding(&f)?, f)))
        .collect();
    let observations: Vec<Observation> = findings.iter().map(|(o, _)| o.clone()).collect();
    let facts = findings
        .iter()
        .map(|(o, f)| FactOut {
            kif: f.kif.clone(),
            name: m.label(&o.fact.term).to_string(),
            present: o.status == FindingStatus::Present,
            sentence: f.sentence.clone(),
        })
        .collect();
    let ranked = rank(&engine.model, &observations);
    let questions = next_questions(&engine.model, &ranked, &observations, LEADERS, QUESTIONS)
        .into_iter()
        .map(|q| QuestionOut {
            kif: q.fact.kif(),
            name: m.label(&q.fact.term).to_string(),
            p_present: q.p_present,
            gain: q.gain,
        })
        .collect();
    let drugs: BTreeSet<String> = named_terms(&paragraphs, &engine.drug_names);
    let drug_notes = check(m, &drugs, &observations)
        .into_iter()
        .filter(DrugNote::is_pertinent)
        .collect();
    let candidates = ranked.len();
    let ranked = ranked
        .into_iter()
        .take(SHOWN)
        .map(|r| CandidateOut {
            name: m.label(&r.condition).to_string(),
            icd10: m
                .conditions
                .iter()
                .find(|c| c.term == r.condition)
                .map(|c| c.icd10.clone())
                .unwrap_or_default(),
            score: r.score,
            terms: r
                .terms
                .into_iter()
                .map(|t| {
                    let term = t
                        .row
                        .map(|i| m.rows[i].value.as_str())
                        .unwrap_or(t.fact.as_str());
                    TermOut {
                        weight: t.weight,
                        name: m.label(term).to_string(),
                        why: match t.reason {
                            Reason::Observed(FindingStatus::Present) => "observed",
                            Reason::Observed(FindingStatus::Absent) => "ruled out",
                            Reason::Unmentioned => "not mentioned",
                        },
                        row: t.row.map(|i| row_out(m, i)),
                    }
                })
                .collect(),
            condition: r.condition,
        })
        .collect();
    Analysis {
        facts,
        candidates,
        ranked,
        questions,
        drugs: drugs.into_iter().collect(),
        drug_notes,
    }
}
