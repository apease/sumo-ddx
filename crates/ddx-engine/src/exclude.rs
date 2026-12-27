//! Hard exclusion by consistency: a condition is excluded when the case plus
//! "the patient has it" is refuted, and neither the case nor the condition
//! alone is.
//!
//! Each query asks for the control conjecture of [`control_query`], which no
//! sound setup proves; a proof of it from the hypotheses is a refutation of
//! them.

use serde::Serialize;

use crate::facts::Observation;
use crate::matrix::{baseline_hypothesis, control_query, PatientQuery, PATIENT};

/// The patient as the case describes them, without a condition.
pub fn case_hypothesis(observations: &[Observation]) -> String {
    std::iter::once(baseline_hypothesis())
        .chain(observations.iter().map(Observation::kif))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The query whose proof refutes "the case's patient has `condition`".
pub fn exclusion_query(observations: &[Observation], condition: &str) -> PatientQuery {
    PatientQuery {
        hypothesis: format!(
            "{} (attribute {PATIENT} {condition})",
            case_hypothesis(observations)
        ),
        conjecture: control_query(condition).conjecture,
    }
}

/// The query whose proof refutes the case on its own.
pub fn case_query(observations: &[Observation]) -> PatientQuery {
    PatientQuery {
        hypothesis: case_hypothesis(observations),
        conjecture: control_query("").conjecture,
    }
}

/// What the exclusion check found for one condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The case and the condition together are refuted.
    Excluded,
    /// No refutation within the time limit.
    NotRefuted,
    /// The condition alone is refuted: a contradiction in the KB, not
    /// evidence against the condition.
    ContradictoryAxioms,
    /// The case alone is refuted, so no exclusion from it means anything.
    InconsistentCase,
}

/// Classify from the three prover statuses: the case alone, the condition
/// alone, and both together.
pub fn verdict(case_alone: &str, condition_alone: &str, together: &str) -> Verdict {
    if case_alone == "Proved" {
        Verdict::InconsistentCase
    } else if condition_alone == "Proved" {
        Verdict::ContradictoryAxioms
    } else if together == "Proved" {
        Verdict::Excluded
    } else {
        Verdict::NotRefuted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::FindingStatus;
    use crate::facts::{Fact, Shape};

    fn male() -> Observation {
        Observation {
            fact: Fact {
                shape: Shape::Attribute,
                term: "Male".into(),
            },
            status: FindingStatus::Present,
        }
    }

    #[test]
    fn exclusion_adds_the_condition_to_the_case() {
        let q = exclusion_query(&[male()], "Pregnancy");
        assert_eq!(
            q.hypothesis,
            "(instance DdxPatient Human) (attribute DdxPatient Male) (attribute DdxPatient Pregnancy)"
        );
        assert_eq!(q.conjecture, "(instance DdxPatient Plant)");
    }

    #[test]
    fn case_query_has_no_condition() {
        let q = case_query(&[male()]);
        assert_eq!(
            q.hypothesis,
            "(instance DdxPatient Human) (attribute DdxPatient Male)"
        );
        assert_eq!(case_query(&[]).hypothesis, "(instance DdxPatient Human)");
    }

    #[test]
    fn verdicts_blame_the_smallest_refuted_part() {
        assert_eq!(
            verdict("Proved", "Proved", "Proved"),
            Verdict::InconsistentCase
        );
        assert_eq!(
            verdict("Timeout", "Proved", "Proved"),
            Verdict::ContradictoryAxioms
        );
        assert_eq!(verdict("Timeout", "Timeout", "Proved"), Verdict::Excluded);
        assert_eq!(
            verdict("Timeout", "Timeout", "Timeout"),
            Verdict::NotRefuted
        );
    }
}
