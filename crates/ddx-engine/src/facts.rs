//! Patient-level facts: the KIF a matrix row or a case finding means for
//! one patient, [`PATIENT`].

use serde::Serialize;

use crate::case::{Finding, FindingStatus};
use crate::matrix::{Kind, Row, FREQUENCY_RELATION, PATIENT};

/// The shape of a fact's KIF, which follows from the relation of the row it
/// matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// `(attribute P T)`: `diseaseSymptom` values, sex and other attributes.
    Attribute,
    /// An instance of `T` that P experiences: `pathologicSymptom` and
    /// `processSymptom` values.
    Process,
    /// An instance of `T` that is part of P: sites and tissues.
    Part,
    /// An instance of `T` located in P: pathogens and toxins.
    Located,
    /// An instance of `T` bit P: `diseaseVector` values, such as ticks.
    Bitten,
    /// P took part in a process whose patient is an instance of `T`:
    /// `diseaseCarcinogen` values, such as asbestos, read as SUMO's rule for
    /// that relation reads them.
    Exposed,
}

impl Shape {
    /// An exposure: something that happened to the patient rather than a
    /// sign of the condition. A case report seldom says an exposure did not
    /// happen, so one it leaves out is no evidence either way.
    pub fn is_exposure(self) -> bool {
        matches!(self, Shape::Bitten | Shape::Exposed)
    }
}

/// One fact about the patient.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Fact {
    pub shape: Shape,
    pub term: String,
}

impl Fact {
    /// The fact a row's value states about a patient with the condition,
    /// for the kinds a case can report.
    pub fn of_row(row: &Row) -> Option<Self> {
        let shape = match (row.kind, row.relation.as_str()) {
            (Kind::Finding, "diseaseSymptom" | FREQUENCY_RELATION) => Shape::Attribute,
            (Kind::Finding, _) => Shape::Process,
            (Kind::Site | Kind::Tissue, _) => Shape::Part,
            (Kind::Pathogen | Kind::Toxin, _) => Shape::Located,
            (Kind::Vector, _) => Shape::Bitten,
            (Kind::Carcinogen, _) => Shape::Exposed,
            _ => return None,
        };
        Some(Fact {
            shape,
            term: row.value.clone(),
        })
    }

    /// The fact as KIF about [`PATIENT`].
    pub fn kif(&self) -> String {
        let (p, t) = (PATIENT, &self.term);
        match self.shape {
            Shape::Attribute => format!("(attribute {p} {t})"),
            Shape::Process => {
                format!("(exists (?X) (and (instance ?X {t}) (experiencer ?X {p})))")
            }
            Shape::Part => format!("(exists (?X) (and (instance ?X {t}) (part ?X {p})))"),
            Shape::Located => format!("(exists (?X) (and (instance ?X {t}) (located ?X {p})))"),
            Shape::Bitten => format!(
                "(exists (?B ?X) (and (instance ?B Biting) (instance ?X {t}) (agent ?B ?X) (patient ?B {p})))"
            ),
            Shape::Exposed => format!(
                "(exists (?E ?X) (and (instance ?E Process) (instance ?X {t}) (patient ?E ?X) (experiencer ?E {p})))"
            ),
        }
    }

    /// Read back a fact written by [`Fact::kif`]; `None` for any other KIF.
    pub fn parse(kif: &str) -> Option<Self> {
        let words: Vec<&str> = kif
            .split(|c: char| c.is_whitespace() || c == '(' || c == ')')
            .filter(|w| !w.is_empty())
            .collect();
        let (shape, term) = match words.as_slice() {
            ["attribute", p, t] if *p == PATIENT => (Shape::Attribute, *t),
            ["exists", "?X", "and", "instance", "?X", t, rel, "?X", p] if *p == PATIENT => {
                let shape = match *rel {
                    "experiencer" => Shape::Process,
                    "part" => Shape::Part,
                    "located" => Shape::Located,
                    _ => return None,
                };
                (shape, *t)
            }
            ["exists", "?B", "?X", "and", "instance", "?B", "Biting", "instance", "?X", t, "agent", "?B", "?X", "patient", "?B", p]
                if *p == PATIENT =>
            {
                (Shape::Bitten, *t)
            }
            ["exists", "?E", "?X", "and", "instance", "?E", "Process", "instance", "?X", t, "patient", "?E", "?X", "experiencer", "?E", p]
                if *p == PATIENT =>
            {
                (Shape::Exposed, *t)
            }
            _ => return None,
        };
        let fact = Fact {
            shape,
            term: term.to_string(),
        };
        (fact.kif() == normalize(kif)).then_some(fact)
    }
}

fn normalize(kif: &str) -> String {
    kif.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A case fact and whether it was observed or ruled out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub fact: Fact,
    pub status: FindingStatus,
}

impl Observation {
    /// The observation a case finding records, if its KIF is a [`Fact`].
    pub fn of_finding(finding: &Finding) -> Option<Self> {
        Some(Observation {
            fact: Fact::parse(&finding.kif)?,
            status: finding.status,
        })
    }

    /// The observation as a KIF hypothesis.
    pub fn kif(&self) -> String {
        match self.status {
            FindingStatus::Present => self.fact.kif(),
            FindingStatus::Absent => format!("(not {})", self.fact.kif()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::Basis;

    fn row(kind: Kind, relation: &str, value: &str) -> Row {
        Row {
            condition: "C".into(),
            kind,
            relation: relation.into(),
            value: value.into(),
            basis: Basis::Inherited { from: "P".into() },
            band: None,
            proof: None,
        }
    }

    #[test]
    fn shapes_follow_the_relation() {
        let f = |k, r| Fact::of_row(&row(k, r, "T")).map(|f| f.shape);
        assert_eq!(f(Kind::Finding, "diseaseSymptom"), Some(Shape::Attribute));
        assert_eq!(f(Kind::Finding, FREQUENCY_RELATION), Some(Shape::Attribute));
        assert_eq!(f(Kind::Finding, "pathologicSymptom"), Some(Shape::Process));
        assert_eq!(f(Kind::Site, "diseaseSite"), Some(Shape::Part));
        assert_eq!(f(Kind::Pathogen, "diseasePathogen"), Some(Shape::Located));
        assert_eq!(f(Kind::Toxin, "diseaseToxin"), Some(Shape::Located));
        assert_eq!(f(Kind::Vector, "diseaseVector"), Some(Shape::Bitten));
        assert_eq!(
            f(Kind::Carcinogen, "diseaseCarcinogen"),
            Some(Shape::Exposed)
        );
        assert_eq!(f(Kind::Transmission, "diseaseTransmission"), None);
        assert_eq!(f(Kind::Gene, "diseaseGene"), None);
    }

    #[test]
    fn kif_round_trips() {
        for shape in [
            Shape::Attribute,
            Shape::Process,
            Shape::Part,
            Shape::Located,
            Shape::Bitten,
            Shape::Exposed,
        ] {
            let fact = Fact {
                shape,
                term: "Fever".into(),
            };
            assert_eq!(Fact::parse(&fact.kif()), Some(fact));
        }
    }

    #[test]
    fn exposures_read_as_sumo_states_them() {
        let tick = Fact {
            shape: Shape::Bitten,
            term: "Tick".into(),
        };
        assert_eq!(
            tick.kif(),
            "(exists (?B ?X) (and (instance ?B Biting) (instance ?X Tick) (agent ?B ?X) (patient ?B DdxPatient)))"
        );
        let asbestos = Fact {
            shape: Shape::Exposed,
            term: "Asbestos".into(),
        };
        assert!(asbestos.kif().contains("(experiencer ?E DdxPatient)"));
        assert!(tick.shape.is_exposure() && asbestos.shape.is_exposure());
        assert!(!Shape::Located.is_exposure());
        assert_eq!(
            Fact::parse(&tick.kif().replace("agent ?B ?X", "agent ?X ?B")),
            None
        );
    }

    #[test]
    fn rejects_other_kif() {
        assert_eq!(Fact::parse("(attribute Someone Fever)"), None);
        assert_eq!(Fact::parse("(instance DdxPatient Human)"), None);
        assert_eq!(
            Fact::parse("(exists (?X) (and (instance ?X Lung) (part ?X DdxPatient) (x)))"),
            None
        );
        assert_eq!(Fact::parse(""), None);
    }

    #[test]
    fn absent_observations_are_negated() {
        let o = Observation {
            fact: Fact {
                shape: Shape::Attribute,
                term: "Fever".into(),
            },
            status: FindingStatus::Absent,
        };
        assert_eq!(o.kif(), "(not (attribute DdxPatient Fever))");
    }
}
