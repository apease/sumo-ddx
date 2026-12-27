//! Ranking conditions against a case: a naive-Bayes log-likelihood over the
//! matrix, with every term kept so the score can be explained.
//!
//! For a fact `f`, the background rate `q(f)` is the share of conditions
//! with a row giving `f`, smoothed. `P(f | C)` is [`STATED`] when the matrix
//! has such a row of `C` (or `q(f)` if that is higher), and `q(f)` otherwise, so a common finding a
//! condition does not list is no evidence against it and a rare one it does
//! list is strong evidence for it. An observed fact adds
//! `ln(P(f | C) / q(f))`, a ruled-out fact `ln((1 - P(f | C)) / (1 - q(f)))`,
//! and a fact of `C` the case does not mention `ln(1 - STATED * MENTIONED)`.
//! Terms that are zero, from facts `C` does not have, are left out.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::case::FindingStatus;
use crate::facts::{Fact, Observation};
use crate::matrix::{Basis, Matrix, Row};

/// `P(f | C)` for a fact the matrix states of `C`, until SUMO gives
/// frequencies.
pub const STATED: f64 = 0.5;
/// The chance that a case report mentions a finding the patient has.
pub const MENTIONED: f64 = 0.5;

/// Which matrix rows a model uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowSet {
    /// Only facts SUMO states of the condition itself: the scorer without
    /// inheritance or rules.
    Direct,
    /// Stated facts, plus inherited and rule rows the prover confirmed for
    /// the condition without the confirmation being trivial.
    Proved,
    /// Every row.
    All,
}

impl RowSet {
    pub const ALL: [RowSet; 3] = [RowSet::Direct, RowSet::Proved, RowSet::All];

    pub fn admits(self, row: &Row) -> bool {
        match (self, &row.basis) {
            (RowSet::All, _) | (_, Basis::Direct { .. }) => true,
            (RowSet::Direct, _) => false,
            (RowSet::Proved, _) => row
                .proof
                .as_ref()
                .is_some_and(|p| p.status == "Proved" && p.baseline.as_deref() != Some("Proved")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RowSet::Direct => "direct",
            RowSet::Proved => "proved",
            RowSet::All => "all",
        }
    }
}

/// The facts of each condition under one [`RowSet`].
#[derive(Debug, Clone)]
pub struct Model {
    pub rows: RowSet,
    /// Condition -> fact -> index of the first matrix row giving it.
    facts: BTreeMap<String, BTreeMap<Fact, usize>>,
    /// How many conditions have each fact.
    prevalence: BTreeMap<Fact, usize>,
    conditions: usize,
}

impl Model {
    pub fn new(matrix: &Matrix, rows: RowSet) -> Self {
        let mut facts: BTreeMap<String, BTreeMap<Fact, usize>> = BTreeMap::new();
        for (i, row) in matrix.rows.iter().enumerate() {
            if !rows.admits(row) {
                continue;
            }
            if let Some(fact) = Fact::of_row(row) {
                facts
                    .entry(row.condition.clone())
                    .or_default()
                    .entry(fact)
                    .or_insert(i);
            }
        }
        let mut prevalence: BTreeMap<Fact, usize> = BTreeMap::new();
        for f in facts.values().flat_map(|m| m.keys()) {
            *prevalence.entry(f.clone()).or_default() += 1;
        }
        Model {
            rows,
            facts,
            prevalence,
            conditions: matrix.conditions.len(),
        }
    }

    fn background(&self, fact: &Fact) -> Option<f64> {
        let n = *self.prevalence.get(fact)?;
        Some((n as f64 + 1.0) / (self.conditions as f64 + 2.0))
    }
}

/// Why a term is in a score.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The case reports the fact present or absent.
    Observed(FindingStatus),
    /// The condition has the fact and the case does not mention it.
    Unmentioned,
}

/// One term of a score.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Term {
    pub fact: String,
    pub reason: Reason,
    pub weight: f64,
    /// The matrix row that states the fact of the condition, if any.
    pub row: Option<usize>,
}

/// A candidate condition and its score.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ranked {
    pub condition: String,
    pub score: f64,
    pub terms: Vec<Term>,
}

/// Every condition with at least one observed fact, best first; ties keep
/// alphabetical order.
pub fn rank(model: &Model, observations: &[Observation]) -> Vec<Ranked> {
    let observed: Vec<(&Observation, f64)> = observations
        .iter()
        .filter_map(|o| Some((o, model.background(&o.fact)?)))
        .collect();
    let mut out = Vec::new();
    for (condition, facts) in &model.facts {
        let matches_one = observed
            .iter()
            .any(|(o, _)| o.status == FindingStatus::Present && facts.contains_key(&o.fact));
        if !matches_one {
            continue;
        }
        let mut terms = Vec::new();
        for (o, q) in &observed {
            let Some(row) = facts.get(&o.fact).copied() else {
                continue;
            };
            let p = STATED.max(*q);
            let weight = match o.status {
                FindingStatus::Present => (p / q).ln(),
                FindingStatus::Absent => ((1.0 - p) / (1.0 - q)).ln(),
            };
            terms.push(Term {
                fact: o.fact.kif(),
                reason: Reason::Observed(o.status),
                weight,
                row: Some(row),
            });
        }
        for (fact, row) in facts {
            if !observed.iter().any(|(o, _)| &o.fact == fact) {
                terms.push(Term {
                    fact: fact.kif(),
                    reason: Reason::Unmentioned,
                    weight: (1.0 - STATED * MENTIONED).ln(),
                    row: Some(*row),
                });
            }
        }
        let score = terms.iter().map(|t| t.weight).sum();
        out.push(Ranked {
            condition: condition.clone(),
            score,
            terms,
        });
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// The 1-based rank of the best of `targets` in `ranked`, counting every
/// candidate tied with it as ahead of it.
pub fn rank_of(ranked: &[Ranked], targets: &[String]) -> Option<usize> {
    let best = ranked
        .iter()
        .filter(|r| targets.contains(&r.condition))
        .map(|r| r.score)
        .max_by(f64::total_cmp)?;
    Some(ranked.iter().filter(|r| r.score >= best).count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Shape;
    use crate::matrix::{Condition, Kind, ProofSummary, MATRIX_VERSION};

    fn row(condition: &str, value: &str, basis: Basis, proof: Option<&str>) -> Row {
        Row {
            condition: condition.into(),
            kind: Kind::Finding,
            relation: "diseaseSymptom".into(),
            value: value.into(),
            basis,
            proof: proof.map(|status| ProofSummary {
                hypothesis: String::new(),
                conjecture: String::new(),
                status: status.into(),
                baseline: Some("Timeout".into()),
                millis: 0,
                steps: vec![],
            }),
        }
    }

    fn direct() -> Basis {
        Basis::Direct {
            file: "F.kif".into(),
            kif: String::new(),
        }
    }

    fn matrix(rows: Vec<Row>) -> Matrix {
        let mut conditions: Vec<String> = rows.iter().map(|r| r.condition.clone()).collect();
        conditions.sort();
        conditions.dedup();
        Matrix {
            matrix_version: MATRIX_VERSION,
            sumo_revision: None,
            files: vec![],
            conditions: conditions
                .into_iter()
                .map(|term| Condition {
                    term,
                    names: vec![],
                    icd10: vec![],
                    parents: vec![],
                })
                .collect(),
            rows,
            labels: BTreeMap::new(),
        }
    }

    fn obs(term: &str, status: FindingStatus) -> Observation {
        Observation {
            fact: Fact {
                shape: Shape::Attribute,
                term: term.into(),
            },
            status,
        }
    }

    /// Three conditions among twenty others, so background rates are small.
    fn sample() -> Matrix {
        let mut rows = vec![
            row("Cholera", "Diarrhea", direct(), None),
            row("Typhoid", "Fever", direct(), None),
            row("Typhoid", "Diarrhea", direct(), None),
            row("Malaria", "Fever", direct(), None),
            row("Malaria", "Chills", direct(), None),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch", direct(), None)));
        matrix(rows)
    }

    #[test]
    fn more_matching_findings_rank_higher() {
        let m = Model::new(&sample(), RowSet::All);
        let r = rank(
            &m,
            &[
                obs("Fever", FindingStatus::Present),
                obs("Diarrhea", FindingStatus::Present),
            ],
        );
        assert_eq!(r[0].condition, "Typhoid");
        assert_eq!(r.len(), 3);
        assert!(r.iter().all(|c| c.score.is_finite()));
        let sum: f64 = r[0].terms.iter().map(|t| t.weight).sum();
        assert!((sum - r[0].score).abs() < 1e-12);
    }

    #[test]
    fn ruled_out_findings_count_against() {
        let m = Model::new(&sample(), RowSet::All);
        let r = rank(
            &m,
            &[
                obs("Fever", FindingStatus::Present),
                obs("Chills", FindingStatus::Absent),
            ],
        );
        assert_eq!(r[0].condition, "Typhoid");
        assert_eq!(rank_of(&r, &["Malaria".into()]), Some(2));
    }

    #[test]
    fn a_stated_finding_never_counts_against() {
        let m = Model::new(
            &matrix(vec![
                row("A", "Fever", direct(), None),
                row("B", "Fever", direct(), None),
            ]),
            RowSet::All,
        );
        let r = rank(&m, &[obs("Fever", FindingStatus::Present)]);
        assert!(r.iter().all(|c| c.terms[0].weight >= 0.0));
    }

    #[test]
    fn unknown_facts_and_no_matches_give_no_candidates() {
        let m = Model::new(&sample(), RowSet::All);
        assert!(rank(&m, &[obs("Rash", FindingStatus::Present)]).is_empty());
        assert!(rank(&m, &[obs("Fever", FindingStatus::Absent)]).is_empty());
        assert!(rank(&m, &[]).is_empty());
    }

    #[test]
    fn rarer_findings_weigh_more() {
        let m = Model::new(&sample(), RowSet::All);
        let r = rank(&m, &[obs("Chills", FindingStatus::Present)]);
        let fever = rank(&m, &[obs("Fever", FindingStatus::Present)]);
        assert!(r[0].terms[0].weight > fever[0].terms[0].weight);
        assert!(r[0].terms.iter().all(|t| t.row.is_some()));
    }

    #[test]
    fn ties_count_against_the_target() {
        let m = Model::new(&sample(), RowSet::All);
        let r = rank(&m, &[obs("Fever", FindingStatus::Present)]);
        assert_eq!(rank_of(&r, &["Malaria".into()]), Some(2));
        assert_eq!(rank_of(&r, &["Typhoid".into()]), Some(2));
        assert_eq!(rank_of(&r, &["Cholera".into()]), None);
    }

    #[test]
    fn row_sets_filter_by_basis_and_proof() {
        let inherited = || Basis::Inherited { from: "P".into() };
        let m = matrix(vec![
            row("A", "Fever", direct(), None),
            row("B", "Fever", inherited(), Some("Proved")),
            row("C", "Fever", inherited(), Some("Timeout")),
            row("D", "Fever", inherited(), None),
        ]);
        let candidates = |rows| {
            rank(
                &Model::new(&m, rows),
                &[obs("Fever", FindingStatus::Present)],
            )
            .into_iter()
            .map(|r| r.condition)
            .collect::<Vec<_>>()
        };
        assert_eq!(candidates(RowSet::Direct), ["A"]);
        assert_eq!(candidates(RowSet::Proved), ["A", "B"]);
        assert_eq!(candidates(RowSet::All), ["A", "B", "C", "D"]);
    }

    #[test]
    fn trivial_proofs_are_not_admitted() {
        let mut r = row(
            "B",
            "Fever",
            Basis::Inherited { from: "P".into() },
            Some("Proved"),
        );
        r.proof.as_mut().unwrap().baseline = Some("Proved".into());
        assert!(!RowSet::Proved.admits(&r));
    }
}
