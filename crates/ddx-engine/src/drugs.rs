//! The medication check: for the drugs a case names, the SUMO facts that
//! offer a drug-induced explanation of its findings or warn of an
//! interaction. It is reported beside the ranking, not scored.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::case::FindingStatus;
use crate::facts::Observation;
use crate::matrix::{DrugFact, Matrix, SIDE_EFFECT_RELATION};

/// One thing the check found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DrugNote {
    /// `drug` (through the class `via`) has `effect` as an adverse or side
    /// effect; `observed` when the case reports that effect present.
    AdverseEffect {
        drug: String,
        via: String,
        effect: String,
        observed: bool,
    },
    /// Two of the case's drugs are contraindicated together.
    Contraindicated { drug: String, other: String },
    /// `inhibitor` inhibits `enzyme`, which metabolizes `drug`.
    SharedEnzyme {
        inhibitor: String,
        drug: String,
        enzyme: String,
    },
}

impl DrugNote {
    /// Whether the note explains an observed finding or warns of an
    /// interaction, rather than listing an effect the case does not show.
    pub fn is_pertinent(&self) -> bool {
        !matches!(
            self,
            DrugNote::AdverseEffect {
                observed: false,
                ..
            }
        )
    }
}

/// The facts that apply to `drug`, each with the class it was stated of.
fn facts_of<'a>(matrix: &'a Matrix, drug: &str) -> Vec<&'a DrugFact> {
    let classes = matrix.drug_classes.get(drug).cloned().unwrap_or_default();
    matrix
        .drug_facts
        .iter()
        .filter(|f| classes.contains(&f.drug))
        .collect()
}

/// Run the check for `drugs` against the case's observations.
pub fn check(
    matrix: &Matrix,
    drugs: &BTreeSet<String>,
    observations: &[Observation],
) -> Vec<DrugNote> {
    let present: BTreeSet<&str> = observations
        .iter()
        .filter(|o| o.status == FindingStatus::Present)
        .map(|o| o.fact.term.as_str())
        .collect();
    let mut out = BTreeSet::new();
    for drug in drugs {
        for f in facts_of(matrix, drug) {
            if f.relation == "adverseEffect" || f.relation == SIDE_EFFECT_RELATION {
                out.insert(DrugNote::AdverseEffect {
                    drug: drug.clone(),
                    via: f.drug.clone(),
                    effect: f.value.clone(),
                    observed: present.contains(f.value.as_str()),
                });
            }
        }
    }
    for a in drugs {
        for b in drugs {
            if a == b {
                continue;
            }
            let b_classes = matrix.drug_classes.get(b).cloned().unwrap_or_default();
            for f in facts_of(matrix, a) {
                if f.relation == "contraindicatedWith" && b_classes.contains(&f.value) {
                    let (x, y) = if a < b { (a, b) } else { (b, a) };
                    out.insert(DrugNote::Contraindicated {
                        drug: x.clone(),
                        other: y.clone(),
                    });
                }
                if f.relation == "enzymeInhibitor"
                    && facts_of(matrix, b)
                        .iter()
                        .any(|g| g.relation == "metabolizedBy" && g.value == f.value)
                {
                    out.insert(DrugNote::SharedEnzyme {
                        inhibitor: a.clone(),
                        drug: b.clone(),
                        enzyme: f.value.clone(),
                    });
                }
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Fact, Shape};
    use crate::matrix::MATRIX_VERSION;
    use std::collections::BTreeMap;

    fn fact(drug: &str, relation: &str, value: &str) -> DrugFact {
        DrugFact {
            drug: drug.into(),
            relation: relation.into(),
            value: value.into(),
            file: "Pharmacology.kif".into(),
        }
    }

    fn matrix() -> Matrix {
        let classes = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Matrix {
            matrix_version: MATRIX_VERSION,
            sumo_revision: None,
            files: vec![],
            conditions: vec![],
            rows: vec![],
            labels: BTreeMap::new(),
            drug_facts: vec![
                fact("Statin", "adverseEffect", "Myopathy"),
                fact("Simvastatin", "contraindicatedWith", "Clarithromycin"),
                fact("Simvastatin", "metabolizedBy", "CYP3A4"),
                fact("Clarithromycin", "enzymeInhibitor", "CYP3A4"),
                fact("Doxycycline", SIDE_EFFECT_RELATION, "Diarrhea"),
            ],
            drug_classes: BTreeMap::from([
                (
                    "Simvastatin".to_string(),
                    classes(&["Simvastatin", "Statin"]),
                ),
                ("Clarithromycin".to_string(), classes(&["Clarithromycin"])),
                ("Doxycycline".to_string(), classes(&["Doxycycline"])),
            ]),
        }
    }

    fn obs(term: &str) -> Observation {
        Observation {
            fact: Fact {
                shape: Shape::Attribute,
                term: term.into(),
            },
            status: FindingStatus::Present,
        }
    }

    fn drugs(d: &[&str]) -> BTreeSet<String> {
        d.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn class_effects_apply_to_members() {
        let notes = check(&matrix(), &drugs(&["Simvastatin"]), &[obs("Myopathy")]);
        assert_eq!(
            notes,
            [DrugNote::AdverseEffect {
                drug: "Simvastatin".into(),
                via: "Statin".into(),
                effect: "Myopathy".into(),
                observed: true,
            }]
        );
        assert!(notes[0].is_pertinent());
    }

    #[test]
    fn interactions_need_both_drugs() {
        let m = matrix();
        let both = check(&m, &drugs(&["Simvastatin", "Clarithromycin"]), &[]);
        assert!(both.contains(&DrugNote::Contraindicated {
            drug: "Clarithromycin".into(),
            other: "Simvastatin".into(),
        }));
        assert!(both.contains(&DrugNote::SharedEnzyme {
            inhibitor: "Clarithromycin".into(),
            drug: "Simvastatin".into(),
            enzyme: "CYP3A4".into(),
        }));
        let one = check(&m, &drugs(&["Clarithromycin"]), &[]);
        assert!(one.is_empty());
    }

    #[test]
    fn unobserved_effects_are_not_pertinent() {
        let notes = check(&matrix(), &drugs(&["Doxycycline"]), &[]);
        assert_eq!(notes.len(), 1);
        assert!(!notes[0].is_pertinent());
        assert!(check(&matrix(), &drugs(&["Unknown"]), &[obs("Myopathy")]).is_empty());
    }
}
