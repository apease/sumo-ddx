//! The next finding to check: the one whose answer is expected to tell the
//! leading candidates apart best.
//!
//! The leading candidates' scores are read as a posterior (a softmax over the
//! top few). For each finding they have and the case does not mention, the
//! chance of a "present" answer is the posterior-weighted `P(f | C)` from the
//! model, and the finding's value is the expected fall in the posterior's
//! entropy once the answer is known.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::facts::{Fact, Observation};
use crate::score::{Model, Ranked};

/// One suggested finding to check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Question {
    pub fact: Fact,
    /// The chance it is present, given the leading candidates.
    pub p_present: f64,
    /// Expected reduction in entropy, in bits.
    pub gain: f64,
}

fn entropy(p: &[f64]) -> f64 {
    p.iter().filter(|&&x| x > 0.0).map(|x| -x * x.log2()).sum()
}

fn normalize(w: &mut [f64]) {
    let total: f64 = w.iter().sum();
    if total > 0.0 {
        w.iter_mut().for_each(|x| *x /= total);
    }
}

/// Up to `n` findings, best first, over the top `top` candidates of `ranked`.
pub fn next_questions(
    model: &Model,
    ranked: &[Ranked],
    observations: &[Observation],
    top: usize,
    n: usize,
) -> Vec<Question> {
    let leaders = &ranked[..ranked.len().min(top)];
    if leaders.len() < 2 {
        return vec![];
    }
    let best = leaders[0].score;
    let mut prior: Vec<f64> = leaders.iter().map(|r| (r.score - best).exp()).collect();
    normalize(&mut prior);
    let h0 = entropy(&prior);
    let seen: BTreeSet<&Fact> = observations.iter().map(|o| &o.fact).collect();
    let candidates: BTreeSet<&Fact> = leaders
        .iter()
        .flat_map(|r| model.facts_of(&r.condition))
        .filter(|f| !seen.contains(f))
        .collect();
    let mut out: Vec<Question> = candidates
        .into_iter()
        .filter_map(|fact| {
            let p: Vec<f64> = leaders
                .iter()
                .map(|r| model.likelihood(&r.condition, fact))
                .collect::<Option<_>>()?;
            let p_present: f64 = prior.iter().zip(&p).map(|(w, p)| w * p).sum();
            let mut yes: Vec<f64> = prior.iter().zip(&p).map(|(w, p)| w * p).collect();
            let mut no: Vec<f64> = if fact.shape.is_exposure() {
                prior.clone()
            } else {
                prior.iter().zip(&p).map(|(w, p)| w * (1.0 - p)).collect()
            };
            normalize(&mut yes);
            normalize(&mut no);
            let expected = p_present * entropy(&yes) + (1.0 - p_present) * entropy(&no);
            Some(Question {
                fact: fact.clone(),
                p_present,
                gain: h0 - expected,
            })
        })
        .collect();
    out.sort_by(|a, b| b.gain.total_cmp(&a.gain).then(a.fact.cmp(&b.fact)));
    out.truncate(n);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::FindingStatus;
    use crate::facts::Shape;
    use crate::matrix::{Basis, Condition, Kind, Matrix, Row, MATRIX_VERSION};
    use crate::score::{rank, RowSet};
    use std::collections::BTreeMap;

    fn row(condition: &str, value: &str) -> Row {
        Row {
            condition: condition.into(),
            kind: Kind::Finding,
            relation: "diseaseSymptom".into(),
            value: value.into(),
            basis: Basis::Direct {
                file: String::new(),
                kif: String::new(),
            },
            band: None,
            proof: None,
        }
    }

    fn model(rows: Vec<Row>) -> Model {
        let mut terms: Vec<String> = rows.iter().map(|r| r.condition.clone()).collect();
        terms.sort();
        terms.dedup();
        let m = Matrix {
            matrix_version: MATRIX_VERSION,
            sumo_revision: None,
            files: vec![],
            conditions: terms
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
        };
        Model::new(&m, RowSet::All)
    }

    fn fact(term: &str) -> Fact {
        Fact {
            shape: Shape::Attribute,
            term: term.into(),
        }
    }

    fn present(term: &str) -> Observation {
        Observation {
            fact: fact(term),
            status: FindingStatus::Present,
        }
    }

    #[test]
    fn the_distinguishing_finding_comes_first() {
        let mut rows = vec![
            row("Malaria", "Fever"),
            row("Malaria", "Chills"),
            row("Malaria", "Headache"),
            row("Dengue", "Fever"),
            row("Dengue", "Rash"),
            row("Dengue", "Headache"),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch")));
        let m = model(rows);
        let obs = [present("Fever")];
        let ranked = rank(&m, &obs);
        let q = next_questions(&m, &ranked, &obs, 5, 3);
        assert!(!q.is_empty());
        let shared = q.iter().find(|x| x.fact.term == "Headache").map(|x| x.gain);
        let telling = q
            .iter()
            .find(|x| x.fact.term == "Chills")
            .map(|x| x.gain)
            .unwrap();
        assert!(
            shared.is_none_or(|g| g < telling),
            "a finding both share tells less"
        );
        assert!(
            q.iter().all(|x| x.fact.term != "Fever"),
            "an observed finding is not asked"
        );
    }

    #[test]
    fn a_denied_exposure_tells_nothing() {
        let tick = Row {
            kind: Kind::Vector,
            relation: "diseaseVector".into(),
            ..row("LymeDisease", "Tick")
        };
        let mut rows = vec![
            tick,
            row("LymeDisease", "Fever"),
            row("LymeDisease", "Rash"),
            row("Influenza", "Fever"),
            row("Influenza", "Rash"),
        ];
        rows.extend((0..20).map(|i| row(&format!("Other{i:02}"), "Itch")));
        let m = model(rows);
        let obs = [present("Fever"), present("Rash")];
        let ranked = rank(&m, &obs);
        let q = next_questions(&m, &ranked, &obs, 5, 3);
        let bite = q.iter().find(|x| x.fact.shape == Shape::Bitten).unwrap();
        let lyme = m.likelihood("LymeDisease", &bite.fact).unwrap();
        let flu = m.likelihood("Influenza", &bite.fact).unwrap();
        let p = 0.5 * lyme + 0.5 * flu;
        assert!((bite.p_present - p).abs() < 1e-9);
        let h = |w: &[f64]| -> f64 { w.iter().map(|x| -x * x.log2()).sum() };
        let yes = [0.5 * lyme / p, 0.5 * flu / p];
        let h0 = h(&[0.5, 0.5]);
        let denial_uninformative = h0 - (p * h(&yes) + (1.0 - p) * h0);
        assert!(
            (bite.gain - denial_uninformative).abs() < 1e-9,
            "only a reported bite moves the leaders"
        );
    }

    #[test]
    fn no_question_without_a_choice() {
        let m = model(vec![row("Malaria", "Fever"), row("Other", "Itch")]);
        let obs = [present("Fever")];
        let ranked = rank(&m, &obs);
        assert_eq!(ranked.len(), 1);
        assert!(next_questions(&m, &ranked, &obs, 5, 3).is_empty());
        assert!(next_questions(&m, &[], &[], 5, 3).is_empty());
    }
}
