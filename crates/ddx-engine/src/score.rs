//! Ranking conditions against a case: a naive-Bayes log-likelihood over the
//! matrix, with every term kept so the score can be explained.
//!
//! For a fact `f`, the background rate `q(f)` is the share of conditions
//! with a row giving `f`, smoothed. `P(f | C)` is the midpoint of the row's
//! frequency band when it has one ([`band_probability`]), that of an obligate
//! finding for the [`OBLIGATE_RELATIONS`], [`STATED`] (or
//! `q(f)` if that is higher) for a row with no band, and `q(f)` with no row, so a common finding a
//! condition does not list is no evidence against it and a rare one it does
//! list is strong evidence for it. An observed fact adds
//! `ln(P(f | C) / q(f))`, a ruled-out fact `ln((1 - P(f | C)) / (1 - q(f)))`,
//! and a fact of `C` the case does not mention `ln(1 - STATED * MENTIONED)`.
//! Terms that are zero, from facts `C` does not have, are left out. A
//! mechanism ([`OBLIGATE_RELATIONS`]), a toxin ([`SILENT_KINDS`]) or an
//! exposure ([`Shape::is_exposure`](crate::facts::Shape::is_exposure)) that
//! the case does not mention adds nothing, since case reports seldom state
//! them. A denied exposure adds nothing either: patients often miss or
//! forget one, such as a tick bite.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::case::FindingStatus;
use crate::facts::{Fact, Observation};
use crate::matrix::{Basis, Kind, Matrix, ProofVerdict, Row};

/// `P(f | C)` for a fact the matrix states of `C` with no frequency band.
/// Such a fact says the condition has the finding and nothing about how
/// often: the frequency is unknown, and 0.5 is its expected value under a
/// uniform prior. Scoring a seen finding by `q(f)` alone would instead
/// assume `P(f | C) = 1`.
pub const STATED: f64 = 0.5;
/// The chance that a case report mentions a finding the patient has.
pub const MENTIONED: f64 = 0.5;
/// Bounds on `P(f | C)`, so that an obligate or excluded band weighs heavily
/// against a contradicting observation without being infinite.
const P_BOUNDS: (f64, f64) = (0.001, 0.999);

/// Relations whose SUMO axiom gives the finding to every patient with the
/// condition: `diseaseProcess` says the condition consists in the process.
/// Their rows weigh as an `ObligateFinding` when the case reports the process
/// present or absent. What they name is a mechanism (inflammation, necrosis,
/// ulceration) that a case report seldom names even when it is there, so a
/// case that does not mention one is no evidence either way.
pub const OBLIGATE_RELATIONS: &[&str] = &["diseaseProcess"];

/// Row kinds whose value a case report seldom names even when it is there,
/// so a case that does not mention one is no evidence against the
/// condition: a toxin is inferred from the disease, not reported.
pub const SILENT_KINDS: &[Kind] = &[Kind::Toxin];

/// What a model knows of one fact of one condition.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stated {
    /// The matrix row giving the fact.
    row: usize,
    /// `P(f | C)` from the row's band or relation, when it has one.
    p: Option<f64>,
    /// Whether a case that does not mention the fact counts against `C`.
    counts_unmentioned: bool,
}

/// `P(f | C)` for a `FindingFrequencyAttribute`: the midpoint of its range.
pub fn band_probability(band: &str) -> Option<f64> {
    Some(match band {
        "ObligateFinding" => 1.0,
        "VeryFrequentFinding" => 0.895,
        "FrequentFinding" => 0.545,
        "OccasionalFinding" => 0.17,
        "VeryRareFinding" => 0.025,
        "ExcludedFinding" => 0.0,
        _ => return None,
    })
}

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
            (RowSet::Proved, _) => row.proof_verdict() == Some(ProofVerdict::Proved),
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
    /// Condition -> fact -> the matrix row giving it, and `P(f | C)` from
    /// its band when it has one.
    facts: BTreeMap<String, BTreeMap<Fact, Stated>>,
    /// How many conditions have each fact.
    prevalence: BTreeMap<Fact, usize>,
    conditions: usize,
}

impl Model {
    pub fn new(matrix: &Matrix, rows: RowSet) -> Self {
        let mut facts: BTreeMap<String, BTreeMap<Fact, Stated>> = BTreeMap::new();
        for (i, row) in matrix.rows.iter().enumerate() {
            if !rows.admits(row) {
                continue;
            }
            if let Some(fact) = Fact::of_row(row) {
                let mechanism =
                    row.band.is_none() && OBLIGATE_RELATIONS.contains(&row.relation.as_str());
                let p = match &row.band {
                    Some(band) => band_probability(band),
                    None if mechanism => band_probability("ObligateFinding"),
                    None => None,
                };
                let stated = Stated {
                    row: i,
                    p,
                    counts_unmentioned: !mechanism
                        && !SILENT_KINDS.contains(&row.kind)
                        && !fact.shape.is_exposure(),
                };
                let slot = facts
                    .entry(row.condition.clone())
                    .or_default()
                    .entry(fact)
                    .or_insert(stated);
                if slot.p.is_none() && p.is_some() {
                    *slot = stated;
                }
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

    /// The facts the model holds for `condition`.
    pub fn facts_of<'a>(&'a self, condition: &str) -> impl Iterator<Item = &'a Fact> + 'a {
        self.facts.get(condition).into_iter().flat_map(|m| m.keys())
    }

    /// `P(f | C)` as [`rank`] uses it: from the row's band, as obligate for a
    /// mechanism, [`STATED`] (or `q(f)` if higher) for an unbanded row, and
    /// `q(f)` when `C` has no row for `f`. `None` for a fact no condition has.
    pub fn likelihood(&self, condition: &str, fact: &Fact) -> Option<f64> {
        let q = self.background(fact)?;
        let p = match self.facts.get(condition).and_then(|m| m.get(fact)) {
            Some(stated) => stated.p.unwrap_or(STATED.max(q)),
            None => q,
        };
        Some(p.clamp(P_BOUNDS.0, P_BOUNDS.1))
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
            if o.status == FindingStatus::Absent && o.fact.shape.is_exposure() {
                continue;
            }
            let Some(Stated { row, p: band, .. }) = facts.get(&o.fact).copied() else {
                continue;
            };
            let p = band.unwrap_or(STATED.max(*q)).clamp(P_BOUNDS.0, P_BOUNDS.1);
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
        for (fact, stated) in facts {
            if stated.counts_unmentioned && !observed.iter().any(|(o, _)| &o.fact == fact) {
                let p = stated.p.unwrap_or(STATED).clamp(P_BOUNDS.0, P_BOUNDS.1);
                terms.push(Term {
                    fact: fact.kif(),
                    reason: Reason::Unmentioned,
                    weight: (1.0 - p * MENTIONED).ln(),
                    row: Some(stated.row),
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
            band: None,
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
            drug_facts: vec![],
            drug_classes: BTreeMap::new(),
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

    fn banded(condition: &str, value: &str, band: &str) -> Row {
        Row {
            relation: crate::matrix::FREQUENCY_RELATION.into(),
            band: Some(band.into()),
            ..row(condition, value, direct(), None)
        }
    }

    #[test]
    fn bands_set_the_likelihood() {
        let mut rows = vec![
            banded("Cholera", "Diarrhea", "VeryFrequentFinding"),
            banded("Cholera", "Fever", "VeryRareFinding"),
            banded("Typhoid", "Fever", "VeryFrequentFinding"),
            row("Typhoid", "Diarrhea", direct(), None),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch", direct(), None)));
        let m = Model::new(&matrix(rows), RowSet::All);
        let fever = rank(&m, &[obs("Fever", FindingStatus::Present)]);
        let cholera = fever.iter().find(|r| r.condition == "Cholera").unwrap();
        let typhoid = fever.iter().find(|r| r.condition == "Typhoid").unwrap();
        assert!(
            cholera.terms[0].weight < 0.0,
            "a very rare finding counts against"
        );
        assert!(typhoid.score > cholera.score);
        assert_eq!(band_probability("FrequentFinding"), Some(0.545));
        assert_eq!(band_probability("Often"), None);
    }

    #[test]
    fn a_missing_obligate_finding_weighs_heavily() {
        let mut rows = vec![
            banded("A", "Rash", "ObligateFinding"),
            row("A", "Fever", direct(), None),
            row("B", "Fever", direct(), None),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch", direct(), None)));
        let m = Model::new(&matrix(rows), RowSet::All);
        let r = rank(
            &m,
            &[
                obs("Fever", FindingStatus::Present),
                obs("Rash", FindingStatus::Absent),
            ],
        );
        assert_eq!(r[0].condition, "B");
        let a = r.iter().find(|c| c.condition == "A").unwrap();
        assert!(a.score.is_finite() && a.score < r[0].score - 5.0);
    }

    #[test]
    fn a_disease_process_weighs_as_obligate() {
        let process = |c: &str, relation: &str| Row {
            relation: relation.into(),
            ..row(c, "Colitis", direct(), None)
        };
        let mut rows = vec![
            process("A", "diseaseProcess"),
            process("B", "processSymptom"),
            row("A", "Fever", direct(), None),
            row("B", "Fever", direct(), None),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch", direct(), None)));
        let m = Model::new(&matrix(rows), RowSet::All);
        let colitis = |status| Observation {
            fact: Fact {
                shape: Shape::Process,
                term: "Colitis".into(),
            },
            status,
        };
        let seen = rank(&m, &[colitis(FindingStatus::Present)]);
        assert_eq!(seen[0].condition, "A");
        let ruled_out = rank(
            &m,
            &[
                colitis(FindingStatus::Absent),
                obs("Fever", FindingStatus::Present),
            ],
        );
        assert_eq!(ruled_out[0].condition, "B");
        let score = |c: &str| ruled_out.iter().find(|r| r.condition == c).unwrap().score;
        assert!(score("A") < score("B") - 5.0);
        let silent = rank(&m, &[obs("Fever", FindingStatus::Present)]);
        let a = silent.iter().find(|r| r.condition == "A").unwrap();
        assert!(
            a.terms.iter().all(|t| t.reason != Reason::Unmentioned),
            "an unmentioned mechanism costs nothing"
        );
    }

    #[test]
    fn exposures_count_when_reported_and_not_when_left_out() {
        let vector = |c: &str| Row {
            kind: Kind::Vector,
            relation: "diseaseVector".into(),
            ..row(c, "Tick", direct(), None)
        };
        let mut rows = vec![
            vector("LymeDisease"),
            row("LymeDisease", "Fever", direct(), None),
            row("Influenza", "Fever", direct(), None),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch", direct(), None)));
        let m = Model::new(&matrix(rows), RowSet::All);
        let tick = |status| Observation {
            fact: Fact {
                shape: Shape::Bitten,
                term: "Tick".into(),
            },
            status,
        };
        let score = |r: &[Ranked], c: &str| r.iter().find(|x| x.condition == c).unwrap().score;
        let fever = obs("Fever", FindingStatus::Present);
        let silent = rank(&m, std::slice::from_ref(&fever));
        assert!(
            (score(&silent, "LymeDisease") - score(&silent, "Influenza")).abs() < 1e-12,
            "an unmentioned exposure costs nothing"
        );
        let bitten = rank(&m, &[fever.clone(), tick(FindingStatus::Present)]);
        assert_eq!(bitten[0].condition, "LymeDisease");
        assert!(score(&bitten, "LymeDisease") > score(&bitten, "Influenza") + 1.5);
        let denied = rank(&m, &[fever.clone(), tick(FindingStatus::Absent)]);
        assert_eq!(score(&denied, "LymeDisease"), score(&silent, "LymeDisease"));
    }

    #[test]
    fn an_unmentioned_toxin_costs_nothing() {
        let toxin = Row {
            kind: Kind::Toxin,
            relation: "diseaseToxin".into(),
            ..row("Pertussis", "PertussisToxin", direct(), None)
        };
        let mut rows = vec![
            toxin,
            row("Pertussis", "Coughing", direct(), None),
            row("Bronchitis", "Coughing", direct(), None),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch", direct(), None)));
        let m = Model::new(&matrix(rows), RowSet::All);
        let r = rank(&m, &[obs("Coughing", FindingStatus::Present)]);
        let p = r.iter().find(|x| x.condition == "Pertussis").unwrap();
        assert!(p.terms.iter().all(|t| t.reason != Reason::Unmentioned));
    }

    #[test]
    fn a_banded_row_wins_over_a_plain_one() {
        let m = Model::new(
            &matrix(vec![
                row("A", "Fever", direct(), None),
                banded("A", "Fever", "VeryRareFinding"),
            ]),
            RowSet::All,
        );
        let r = rank(&m, &[obs("Fever", FindingStatus::Present)]);
        assert_eq!(r[0].terms[0].row, Some(1));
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
