//! The findings matrix: what SUMO states or implies about each condition.
//!
//! `ddx-compile` builds one per SUMO revision. Rows come from facts the KB
//! states directly, from a parent condition's facts ([`Basis::Inherited`]),
//! or from a KB rule ([`Basis::Rule`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The only matrix version this crate reads.
pub const MATRIX_VERSION: u32 = 4;

/// What a row says about its condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Finding,
    Site,
    Tissue,
    Pathogen,
    Transmission,
    Vector,
    Toxin,
    Deficiency,
    Sequela,
    Neoplasm,
    Carcinogen,
    Gene,
}

/// The SUMO binary relations a row can come from, and the kind each gives.
/// Argument 1 of each is the condition.
pub const RELATIONS: &[(&str, Kind)] = &[
    ("diseaseSymptom", Kind::Finding),
    ("pathologicSymptom", Kind::Finding),
    ("processSymptom", Kind::Finding),
    ("diseaseSite", Kind::Site),
    ("diseaseTissue", Kind::Tissue),
    ("diseasePathogen", Kind::Pathogen),
    ("diseaseTransmission", Kind::Transmission),
    ("diseaseVector", Kind::Vector),
    ("diseaseToxin", Kind::Toxin),
    ("diseaseDeficiency", Kind::Deficiency),
    ("diseaseSequela", Kind::Sequela),
    ("diseaseNeoplasm", Kind::Neoplasm),
    ("diseaseCarcinogen", Kind::Carcinogen),
    ("diseaseGene", Kind::Gene),
];

/// The ternary relation that states a finding with its HPO frequency band;
/// its rows are [`Kind::Finding`] rows with [`Row::band`] set.
pub const FREQUENCY_RELATION: &str = "diseaseSymptomFrequency";

/// SUMO's binary pharmacology relations a drug check reads; argument 1 is the
/// drug class. `sideEffectState`, which is ternary, is read as well, with its
/// third argument as the value.
pub const DRUG_RELATIONS: &[&str] = &[
    "adverseEffect",
    "contraindicatedWith",
    "metabolizedBy",
    "enzymeInhibitor",
];

/// The ternary relation whose third argument is a drug's side effect.
pub const SIDE_EFFECT_RELATION: &str = "sideEffectState";

/// One pharmacology fact about a drug class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrugFact {
    pub drug: String,
    pub relation: String,
    pub value: String,
    pub file: String,
}

/// The kind a relation gives, if it is one of [`RELATIONS`].
pub fn kind_of(relation: &str) -> Option<Kind> {
    RELATIONS
        .iter()
        .find(|(r, _)| *r == relation)
        .map(|(_, k)| *k)
}

/// Why a row is in the matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Basis {
    /// The KB states the fact.
    Direct { file: String, kif: String },
    /// A condition this one is a `subAttribute` of states the fact.
    Inherited { from: String },
    /// A KB rule derives the fact from the named rows' values.
    Rule { rule: String, from: String },
}

/// One fact about a condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub condition: String,
    pub kind: Kind,
    pub relation: String,
    pub value: String,
    pub basis: Basis,
    /// For a [`FREQUENCY_RELATION`] row, the `FindingFrequencyAttribute`.
    #[serde(default)]
    pub band: Option<String>,
    /// The prover's verdict on the patient-level reading of this row, when
    /// one was asked.
    #[serde(default)]
    pub proof: Option<ProofSummary>,
}

/// The outcome of one prover query, kept with the matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofSummary {
    #[serde(default)]
    pub hypothesis: String,
    pub conjecture: String,
    /// SZS-style status, e.g. `Proved`, `Timeout`.
    pub status: String,
    /// When proved: the status of the same conjecture from
    /// [`baseline_hypothesis`] alone. `Proved` there means the row's proof
    /// does not depend on the condition.
    #[serde(default)]
    pub baseline: Option<String>,
    pub millis: u64,
    /// Proof steps in SUO-KIF, empty unless proved.
    #[serde(default)]
    pub steps: Vec<String>,
}

/// What a row's stored prover result means, read together with its basis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofVerdict {
    /// Proved from the condition, and not from an arbitrary human.
    Proved,
    /// Proved, but also from an arbitrary human, so not by the condition.
    Trivial,
    /// An inherited row the prover did not prove. In SUMO `subAttribute`
    /// inheritance is stated over `property`, and `attribute` is only a
    /// subrelation of it, so a patient's attribute does not carry over to the
    /// parent condition: such a row is outside what the KB entails, however
    /// long the prover runs.
    NotEntailedThroughInheritance,
    /// Not proved within the time limit.
    Unproved,
}

impl ProofVerdict {
    /// A short English label.
    pub fn label(self) -> &'static str {
        match self {
            ProofVerdict::Proved => "proved",
            ProofVerdict::Trivial => "proved for any human (trivial)",
            ProofVerdict::NotEntailedThroughInheritance => "not entailed through inheritance",
            ProofVerdict::Unproved => "not proved in the time limit",
        }
    }
}

impl Row {
    /// The verdict on this row's proof, if one was asked.
    pub fn proof_verdict(&self) -> Option<ProofVerdict> {
        let p = self.proof.as_ref()?;
        Some(if p.status == "Proved" {
            if p.baseline.as_deref() == Some("Proved") {
                ProofVerdict::Trivial
            } else {
                ProofVerdict::Proved
            }
        } else if matches!(self.basis, Basis::Inherited { .. }) {
            ProofVerdict::NotEntailedThroughInheritance
        } else {
            ProofVerdict::Unproved
        })
    }
}

/// A condition and what identifies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    pub term: String,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub icd10: Vec<String>,
    /// Direct `subAttribute` parents.
    #[serde(default)]
    pub parents: Vec<String>,
}

/// The compiled matrix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Matrix {
    pub matrix_version: u32,
    /// SUMO git revision the matrix was built from, when known.
    pub sumo_revision: Option<String>,
    pub files: Vec<String>,
    pub conditions: Vec<Condition>,
    pub rows: Vec<Row>,
    /// English `termFormat` names of every row value and every drug.
    #[serde(default)]
    pub labels: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub drug_facts: Vec<DrugFact>,
    /// Each drug term, and the drug classes with facts that it is a
    /// `subclass` of, itself included when it has facts of its own.
    #[serde(default)]
    pub drug_classes: BTreeMap<String, Vec<String>>,
}

impl Matrix {
    /// The first English name of `term`, or the term itself.
    pub fn label<'a>(&'a self, term: &'a str) -> &'a str {
        self.labels
            .get(term)
            .and_then(|n| n.first())
            .or_else(|| {
                self.conditions
                    .iter()
                    .find(|c| c.term == term)
                    .and_then(|c| c.names.first())
            })
            .map(|n| {
                ["a ", "an ", "the "]
                    .iter()
                    .find_map(|a| n.strip_prefix(a))
                    .unwrap_or(n)
            })
            .unwrap_or(term)
    }

    /// Rows about one condition.
    pub fn rows_for<'a>(&'a self, condition: &'a str) -> impl Iterator<Item = &'a Row> + 'a {
        self.rows.iter().filter(move |r| r.condition == condition)
    }
}

/// All ancestors of `term` through `parents`, nearest first, without cycles.
pub fn ancestors(term: &str, parents: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::from([term.to_string()]);
    let mut frontier = vec![term.to_string()];
    while !frontier.is_empty() {
        let mut next = Vec::new();
        for t in &frontier {
            for p in parents.get(t).into_iter().flatten() {
                if seen.insert(p.clone()) {
                    out.push(p.clone());
                    next.push(p.clone());
                }
            }
        }
        frontier = next;
    }
    out
}

/// Add rows each condition inherits from its `subAttribute` ancestors, for
/// every (kind, value) it does not already have. Returns the added rows.
pub fn inherit(conditions: &[Condition], direct: &[Row]) -> Vec<Row> {
    let parents: BTreeMap<String, Vec<String>> = conditions
        .iter()
        .map(|c| (c.term.clone(), c.parents.clone()))
        .collect();
    let mut by_condition: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for r in direct {
        by_condition
            .entry(r.condition.as_str())
            .or_default()
            .push(r);
    }
    let mut out = Vec::new();
    for c in conditions {
        let mut have: BTreeSet<(Kind, String)> = by_condition
            .get(c.term.as_str())
            .into_iter()
            .flatten()
            .map(|r| (r.kind, r.value.clone()))
            .collect();
        for a in ancestors(&c.term, &parents) {
            for r in by_condition.get(a.as_str()).into_iter().flatten() {
                if have.insert((r.kind, r.value.clone())) {
                    out.push(Row {
                        condition: c.term.clone(),
                        kind: r.kind,
                        relation: r.relation.clone(),
                        value: r.value.clone(),
                        basis: Basis::Inherited { from: a.clone() },
                        band: None,
                        proof: None,
                    });
                }
            }
        }
    }
    out
}

/// Apply the KB rule that a disease with transmission route R also has
/// every route R is a `subAttribute` of. `route_parents` maps a route to its
/// direct parents. Returns the added rows.
pub fn generalize_routes(
    rows: &[Row],
    route_parents: &BTreeMap<String, Vec<String>>,
    rule: &str,
) -> Vec<Row> {
    let have: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.kind == Kind::Transmission)
        .map(|r| (r.condition.as_str(), r.value.as_str()))
        .collect();
    let mut added: BTreeSet<(String, String)> = BTreeSet::new();
    let mut out = Vec::new();
    for r in rows.iter().filter(|r| r.kind == Kind::Transmission) {
        for general in ancestors(&r.value, route_parents) {
            if !have.contains(&(r.condition.as_str(), general.as_str()))
                && added.insert((r.condition.clone(), general.clone()))
            {
                out.push(Row {
                    condition: r.condition.clone(),
                    kind: Kind::Transmission,
                    relation: r.relation.clone(),
                    value: general,
                    basis: Basis::Rule {
                        rule: rule.to_string(),
                        from: r.value.clone(),
                    },
                    band: None,
                    proof: None,
                });
            }
        }
    }
    out
}

/// The constant that stands for an arbitrary patient in a [`PatientQuery`].
pub const PATIENT: &str = "DdxPatient";

/// A patient-level reading of a row: from `hypothesis` about a fresh
/// constant, `conjecture` follows.
///
/// The patient is a fresh constant rather than a universally quantified
/// variable, so the query is a plain existential: sigma-rs 2.4.5 translates
/// a top-level `forall` in a conjecture as `exists`, which lets the prover
/// pick a witness for which an implication holds vacuously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatientQuery {
    pub hypothesis: String,
    pub conjecture: String,
}

/// The hypothesis that [`PATIENT`] is a human with `condition`. The type is
/// needed: SUMO's patient-level rules are guarded by the sort of the patient.
pub fn patient_hypothesis(condition: &str) -> String {
    format!("(instance {PATIENT} Human) (attribute {PATIENT} {condition})")
}

/// The hypothesis for a baseline query: a human with no stated condition.
pub fn baseline_hypothesis() -> String {
    format!("(instance {PATIENT} Human)")
}

/// The patient-level query for the kinds SUMO has a patient-level rule
/// for: a patient with the condition carries the pathogen, or has a part of
/// the site's kind.
pub fn patient_query(row: &Row) -> Option<PatientQuery> {
    if !matches!(row.kind, Kind::Pathogen | Kind::Site) {
        return None;
    }
    Some(PatientQuery {
        hypothesis: patient_hypothesis(&row.condition),
        conjecture: crate::facts::Fact::of_row(row)?.kif(),
    })
}

/// A query that must not be provable: if it is, the prover setup is
/// unsound for the matrix and no proof from it can be trusted.
pub fn control_query(condition: &str) -> PatientQuery {
    PatientQuery {
        hypothesis: patient_hypothesis(condition),
        conjecture: format!("(instance {PATIENT} Plant)"),
    }
}

/// Per-condition counts of rows by kind.
pub fn counts(matrix: &Matrix) -> BTreeMap<String, BTreeMap<Kind, usize>> {
    let mut out: BTreeMap<String, BTreeMap<Kind, usize>> = matrix
        .conditions
        .iter()
        .map(|c| (c.term.clone(), BTreeMap::new()))
        .collect();
    for r in &matrix.rows {
        *out.entry(r.condition.clone())
            .or_default()
            .entry(r.kind)
            .or_default() += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cond(term: &str, parents: &[&str]) -> Condition {
        Condition {
            term: term.into(),
            names: vec![],
            icd10: vec![],
            parents: parents.iter().map(|p| p.to_string()).collect(),
        }
    }

    fn row(c: &str, kind: Kind, v: &str) -> Row {
        Row {
            condition: c.into(),
            kind,
            relation: "r".into(),
            value: v.into(),
            basis: Basis::Direct {
                file: "f.kif".into(),
                kif: String::new(),
            },
            band: None,
            proof: None,
        }
    }

    fn proved(status: &str, baseline: Option<&str>) -> Option<ProofSummary> {
        Some(ProofSummary {
            hypothesis: String::new(),
            conjecture: String::new(),
            status: status.into(),
            baseline: baseline.map(str::to_string),
            millis: 0,
            steps: vec![],
        })
    }

    #[test]
    fn proof_verdicts_read_the_basis() {
        let mut direct = row("Gout", Kind::Site, "BodyJoint");
        assert_eq!(direct.proof_verdict(), None);
        direct.proof = proved("Proved", Some("Timeout"));
        assert_eq!(direct.proof_verdict(), Some(ProofVerdict::Proved));
        direct.proof = proved("Proved", Some("Proved"));
        assert_eq!(direct.proof_verdict(), Some(ProofVerdict::Trivial));
        direct.proof = proved("Timeout", None);
        assert_eq!(direct.proof_verdict(), Some(ProofVerdict::Unproved));

        let mut inherited = row("ChronicGout", Kind::Site, "BodyJoint");
        inherited.basis = Basis::Inherited {
            from: "Gout".into(),
        };
        inherited.proof = proved("Timeout", None);
        assert_eq!(
            inherited.proof_verdict(),
            Some(ProofVerdict::NotEntailedThroughInheritance)
        );
        inherited.proof = proved("GaveUp", None);
        assert_eq!(
            inherited.proof_verdict(),
            Some(ProofVerdict::NotEntailedThroughInheritance)
        );
        inherited.proof = proved("Proved", Some("Timeout"));
        assert_eq!(inherited.proof_verdict(), Some(ProofVerdict::Proved));
    }

    #[test]
    fn kinds_of_relations() {
        assert_eq!(kind_of("diseaseSymptom"), Some(Kind::Finding));
        assert_eq!(kind_of("diseaseSite"), Some(Kind::Site));
        assert_eq!(kind_of("instance"), None);
    }

    #[test]
    fn ancestors_are_transitive_and_cycle_safe() {
        let parents = BTreeMap::from([
            ("A".to_string(), vec!["B".to_string()]),
            ("B".to_string(), vec!["C".to_string(), "A".to_string()]),
        ]);
        assert_eq!(ancestors("A", &parents), vec!["B", "C"]);
        assert!(ancestors("C", &parents).is_empty());
        assert!(ancestors("Z", &parents).is_empty());
    }

    #[test]
    fn inherits_missing_rows_only() {
        let conditions = [cond("Typhoid", &["Enteric"]), cond("Enteric", &[])];
        let direct = [
            row("Enteric", Kind::Finding, "Fever"),
            row("Enteric", Kind::Pathogen, "Salmonella"),
            row("Typhoid", Kind::Finding, "Fever"),
        ];
        let added = inherit(&conditions, &direct);
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].condition, "Typhoid");
        assert_eq!(added[0].value, "Salmonella");
        assert_eq!(
            added[0].basis,
            Basis::Inherited {
                from: "Enteric".into()
            }
        );
    }

    #[test]
    fn inherit_with_no_rows_or_conditions() {
        assert!(inherit(&[], &[]).is_empty());
        assert!(inherit(&[cond("A", &["B"])], &[]).is_empty());
    }

    #[test]
    fn generalizes_routes_once() {
        let rows = [
            row("Cholera", Kind::Transmission, "FecalOral"),
            row("Cholera", Kind::Finding, "Diarrhea"),
            row("Typhoid", Kind::Transmission, "FecalOral"),
            row("Typhoid", Kind::Transmission, "Ingestion"),
        ];
        let parents = BTreeMap::from([("FecalOral".to_string(), vec!["Ingestion".to_string()])]);
        let added = generalize_routes(&rows, &parents, "rule");
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].condition, "Cholera");
        assert_eq!(added[0].value, "Ingestion");
    }

    #[test]
    fn queries_only_for_patient_level_kinds() {
        let q = patient_query(&row("Cholera", Kind::Pathogen, "VibrioCholera")).unwrap();
        assert_eq!(
            q.hypothesis,
            "(instance DdxPatient Human) (attribute DdxPatient Cholera)"
        );
        assert!(q.conjecture.contains("(instance ?X VibrioCholera)"));
        assert!(q.conjecture.contains("(located ?X DdxPatient)"));
        assert!(!q.conjecture.contains("forall"));
        assert!(patient_query(&row("Cholera", Kind::Site, "SmallIntestine")).is_some());
        assert!(patient_query(&row("Cholera", Kind::Finding, "Diarrhea")).is_none());
    }

    #[test]
    fn control_query_is_about_the_same_patient() {
        let q = control_query("Cholera");
        assert_eq!(
            q.hypothesis,
            "(instance DdxPatient Human) (attribute DdxPatient Cholera)"
        );
        assert_eq!(q.conjecture, "(instance DdxPatient Plant)");
    }

    #[test]
    fn counts_include_empty_conditions() {
        let m = Matrix {
            matrix_version: MATRIX_VERSION,
            sumo_revision: None,
            files: vec![],
            conditions: vec![cond("A", &[]), cond("B", &[])],
            rows: vec![row("A", Kind::Finding, "Fever")],
            labels: BTreeMap::new(),
            drug_facts: vec![],
            drug_classes: BTreeMap::new(),
        };
        let c = counts(&m);
        assert_eq!(c["A"][&Kind::Finding], 1);
        assert!(c["B"].is_empty());
        assert_eq!(m.rows_for("A").count(), 1);
    }
}
