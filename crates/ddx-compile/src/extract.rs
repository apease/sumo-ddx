//! Read the ground facts the matrix is built from out of a loaded KB.

use std::collections::{BTreeMap, BTreeSet};

use ddx_engine::matrix::{
    ancestors, Basis, Condition, DrugFact, Kind, Row, DRUG_RELATIONS, FREQUENCY_RELATION,
    RELATIONS, SIDE_EFFECT_RELATION,
};
use sigmakee_rs_sdk::{KnowledgeBase, TopLayer};

/// The rule `generalize_routes` applies, as it appears in
/// `MedicalConditions.kif`; used as a pattern to find and cite it.
const ROUTE_RULE: &str = "(=> (and (diseaseTransmission ?DISEASE ?ROUTE) \
     (subAttribute ?ROUTE ?GENERAL)) (diseaseTransmission ?DISEASE ?GENERAL))";

/// Everything the compiler needs from the KB.
pub struct Facts {
    pub conditions: Vec<Condition>,
    pub direct: Vec<Row>,
    /// Every `subAttribute` fact: child -> parents.
    pub parents: BTreeMap<String, Vec<String>>,
    /// The route-generalization rule, with the file it is in.
    pub route_rule: String,
    /// English `termFormat` strings by term.
    pub names: BTreeMap<String, Vec<String>>,
    pub drug_facts: Vec<DrugFact>,
    /// Drug term -> the drug classes with facts it is a `subclass` of.
    pub drug_classes: BTreeMap<String, Vec<String>>,
}

/// Split a ground atom such as `(rel A "b c")` into its elements; `None` for
/// anything with variables or nested terms.
pub fn atom(kif: &str) -> Option<Vec<String>> {
    let body = kif.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut out = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut s = String::new();
            loop {
                match chars.next()? {
                    '"' => break,
                    '\\' => s.push(chars.next()?),
                    ch => s.push(ch),
                }
            }
            out.push(s);
        } else if c == '(' || c == ')' || c == '?' || c == '@' {
            return None;
        } else {
            let mut s = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() || ch == '(' || ch == ')' || ch == '"' {
                    break;
                }
                s.push(ch);
                chars.next();
            }
            out.push(s);
        }
    }
    Some(out)
}

/// Ground root sentences matching `pattern`, each with its file.
fn ground<L: TopLayer>(kb: &KnowledgeBase<L>, pattern: &str) -> Vec<(Vec<String>, String, String)> {
    let mut out = Vec::new();
    for sid in kb.lookup(pattern) {
        let Some(sentence) = kb.sentence(sid) else {
            continue;
        };
        if !sentence.parent.is_empty() {
            continue;
        }
        let kif = kb.sentence_kif_str(sid);
        if let Some(parts) = atom(&kif) {
            let file = kb.files_of(sid).into_iter().next().unwrap_or_default();
            out.push((parts, file, kif));
        }
    }
    out
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// English `termFormat` strings by term.
pub fn names<L: TopLayer>(kb: &KnowledgeBase<L>) -> BTreeMap<String, Vec<String>> {
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(termFormat EnglishWrittenLanguage ?T ?S)") {
        if let [_, _, term, text] = parts.as_slice() {
            names.entry(term.clone()).or_default().push(text.clone());
        }
    }
    names
}

/// [`RELATIONS`] plus every relation the KB declares a `subrelation` of one
/// of them, at any depth, with the kind of the relation it specializes. A
/// fact of a subrelation is a fact of its parent by entailment, so a reader
/// of the parent's facts must read the subrelation's too.
pub fn relations<L: TopLayer>(kb: &KnowledgeBase<L>) -> Vec<(String, Kind)> {
    let mut sub: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(subrelation ?A ?B)") {
        if let [_, child, parent] = parts.as_slice() {
            sub.entry(parent.clone()).or_default().push(child.clone());
        }
    }
    close_under_subrelation(&sub)
}

/// [`RELATIONS`] closed under `sub` (parent -> its direct subrelations).
fn close_under_subrelation(sub: &BTreeMap<String, Vec<String>>) -> Vec<(String, Kind)> {
    let mut out: Vec<(String, Kind)> = RELATIONS.iter().map(|(r, k)| (r.to_string(), *k)).collect();
    let mut i = 0;
    while i < out.len() {
        let (parent, kind) = out[i].clone();
        for child in sub.get(&parent).into_iter().flatten() {
            if !out.iter().any(|(r, _)| r == child) {
                out.push((child.clone(), kind));
            }
        }
        i += 1;
    }
    out
}

/// Whether `term` is a condition a patient can have: an `instance` of
/// `DiseaseOrSyndrome` or of one of its subclasses, directly or, by
/// Merge.kif's rule that a `subAttribute` has its parent's classes, through a
/// `subAttribute` ancestor. A `codeMapping` may name a class (an
/// inflammation, a bacterium, a transport accident), which is no diagnosis.
fn is_condition(
    term: &str,
    instance_of: &BTreeMap<String, Vec<String>>,
    supers: &BTreeMap<String, Vec<String>>,
    sub_attribute_of: &BTreeMap<String, Vec<String>>,
) -> bool {
    let mut seen = BTreeSet::new();
    let mut frontier: Vec<&str> = std::iter::once(term.to_string())
        .chain(ancestors(term, sub_attribute_of))
        .filter_map(|t| instance_of.get(&t))
        .flatten()
        .map(String::as_str)
        .collect();
    while let Some(c) = frontier.pop() {
        if c == "DiseaseOrSyndrome" {
            return true;
        }
        if seen.insert(c) {
            frontier.extend(supers.get(c).into_iter().flatten().map(String::as_str));
        }
    }
    false
}

/// The pharmacology facts of [`DRUG_RELATIONS`] and [`SIDE_EFFECT_RELATION`].
fn drug_facts<L: TopLayer>(kb: &KnowledgeBase<L>) -> Vec<DrugFact> {
    let mut out = Vec::new();
    for relation in DRUG_RELATIONS {
        for (parts, file, _) in ground(kb, &format!("({relation} ?A ?B)")) {
            if let [_, drug, value] = parts.as_slice() {
                out.push(DrugFact {
                    drug: drug.clone(),
                    relation: relation.to_string(),
                    value: value.clone(),
                    file: file_name(&file),
                });
            }
        }
    }
    for (parts, file, _) in ground(kb, &format!("({SIDE_EFFECT_RELATION} ?A ?B ?C)")) {
        if let [_, drug, _, effect] = parts.as_slice() {
            out.push(DrugFact {
                drug: drug.clone(),
                relation: SIDE_EFFECT_RELATION.to_string(),
                value: effect.clone(),
                file: file_name(&file),
            });
        }
    }
    out.sort_by(|a, b| (&a.drug, &a.relation, &a.value).cmp(&(&b.drug, &b.relation, &b.value)));
    out.dedup_by(|a, b| a.drug == b.drug && a.relation == b.relation && a.value == b.value);
    out
}

/// For every drug class with facts, it and each of its `subclass`
/// descendants, mapped to the classes with facts above them.
fn drug_classes(
    facts: &[DrugFact],
    children: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, Vec<String>> {
    let subjects: BTreeSet<&str> = facts.iter().map(|f| f.drug.as_str()).collect();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for subject in subjects {
        let mut seen = BTreeSet::from([subject.to_string()]);
        let mut frontier = vec![subject.to_string()];
        while let Some(t) = frontier.pop() {
            for c in children.get(&t).into_iter().flatten() {
                if seen.insert(c.clone()) {
                    frontier.push(c.clone());
                }
            }
        }
        for t in seen {
            out.entry(t).or_default().push(subject.to_string());
        }
    }
    out
}

/// Read conditions, direct rows and the `subAttribute` taxonomy; `names`
/// supplies each condition's English names.
pub fn extract<L: TopLayer>(kb: &KnowledgeBase<L>, names: BTreeMap<String, Vec<String>>) -> Facts {
    let mut direct = Vec::new();
    for (relation, kind) in relations(kb) {
        for (parts, file, kif) in ground(kb, &format!("({relation} ?A ?B)")) {
            if let [_, condition, value] = parts.as_slice() {
                direct.push(Row {
                    condition: condition.clone(),
                    kind,
                    relation: relation.to_string(),
                    value: value.clone(),
                    basis: Basis::Direct {
                        file: file_name(&file),
                        kif,
                    },
                    band: None,
                    proof: None,
                });
            }
        }
    }
    for (parts, file, kif) in ground(kb, &format!("({FREQUENCY_RELATION} ?A ?B ?C)")) {
        if let [_, condition, value, band] = parts.as_slice() {
            direct.push(Row {
                condition: condition.clone(),
                kind: Kind::Finding,
                relation: FREQUENCY_RELATION.to_string(),
                value: value.clone(),
                basis: Basis::Direct {
                    file: file_name(&file),
                    kif,
                },
                band: Some(band.clone()),
                proof: None,
            });
        }
    }
    // A banded row sorts first, so dedup keeps it over a plain diseaseSymptom.
    direct.sort_by(|a, b| {
        (&a.condition, a.kind, &a.value, a.band.is_none()).cmp(&(
            &b.condition,
            b.kind,
            &b.value,
            b.band.is_none(),
        ))
    });
    direct.dedup_by(|a, b| a.condition == b.condition && a.kind == b.kind && a.value == b.value);

    let mut icd10: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(codeMapping ICD10CM ?C ?T)") {
        if let [_, _, code, term] = parts.as_slice() {
            icd10.entry(term.clone()).or_default().push(code.clone());
        }
    }

    let mut parents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(subAttribute ?A ?B)") {
        if let [_, child, parent] = parts.as_slice() {
            parents
                .entry(child.clone())
                .or_default()
                .push(parent.clone());
        }
    }

    let mut supers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(subclass ?A ?B)") {
        if let [_, child, parent] = parts.as_slice() {
            supers
                .entry(child.clone())
                .or_default()
                .push(parent.clone());
        }
    }
    let mut instance_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(instance ?A ?B)") {
        if let [_, term, class] = parts.as_slice() {
            instance_of
                .entry(term.clone())
                .or_default()
                .push(class.clone());
        }
    }
    icd10.retain(|term, _| is_condition(term, &instance_of, &supers, &parents));

    let mut terms: BTreeSet<String> = direct.iter().map(|r| r.condition.clone()).collect();
    terms.extend(icd10.keys().cloned());
    let mut frontier: Vec<String> = terms.iter().cloned().collect();
    while let Some(t) = frontier.pop() {
        for p in parents.get(&t).into_iter().flatten() {
            if terms.insert(p.clone()) {
                frontier.push(p.clone());
            }
        }
    }

    let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parts, _, _) in ground(kb, "(subclass ?A ?B)") {
        if let [_, child, parent] = parts.as_slice() {
            children
                .entry(parent.clone())
                .or_default()
                .push(child.clone());
        }
    }
    let drug_facts = drug_facts(kb);
    let drug_classes = drug_classes(&drug_facts, &children);

    let conditions = terms
        .into_iter()
        .map(|term| Condition {
            names: names.get(&term).cloned().unwrap_or_default(),
            icd10: icd10.get(&term).cloned().unwrap_or_default(),
            parents: parents.get(&term).cloned().unwrap_or_default(),
            term,
        })
        .collect();

    let route_rule = kb
        .lookup(ROUTE_RULE)
        .into_iter()
        .find(|sid| kb.sentence(*sid).is_some_and(|s| s.parent.is_empty()))
        .map(|sid| {
            let file = kb.files_of(sid).into_iter().next().unwrap_or_default();
            format!("{}: {}", file_name(&file), kb.sentence_kif_str(sid))
        })
        .unwrap_or_else(|| ROUTE_RULE.to_string());

    Facts {
        conditions,
        direct,
        parents,
        route_rule,
        names,
        drug_facts,
        drug_classes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ground_atoms() {
        assert_eq!(
            atom("(diseaseSymptom Cholera Diarrhea)").unwrap(),
            ["diseaseSymptom", "Cholera", "Diarrhea"]
        );
        assert_eq!(
            atom("(termFormat EnglishWrittenLanguage Cholera \"cholera \\\"x\\\"\")").unwrap(),
            [
                "termFormat",
                "EnglishWrittenLanguage",
                "Cholera",
                "cholera \"x\""
            ]
        );
        assert_eq!(
            atom("(codeMapping ICD10CM \"A00\" Cholera)").unwrap()[2],
            "A00"
        );
    }

    #[test]
    fn rejects_non_ground_or_malformed() {
        assert!(atom("(diseaseSymptom ?D Diarrhea)").is_none());
        assert!(atom("(=> (a b) (c d))").is_none());
        assert!(atom("(termFormat E X \"unterminated)").is_none());
        assert!(atom("no parens").is_none());
        assert_eq!(atom("()").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn subrelations_take_their_parent_kind_at_any_depth() {
        let sub = BTreeMap::from([
            (
                "processSymptom".to_string(),
                vec!["diseaseProcess".to_string()],
            ),
            (
                "diseaseProcess".to_string(),
                vec!["diseaseOnlyProcess".to_string()],
            ),
            ("unrelated".to_string(), vec!["other".to_string()]),
            ("diseaseSite".to_string(), vec!["diseaseSite".to_string()]),
        ]);
        let all = close_under_subrelation(&sub);
        let kind = |r: &str| all.iter().find(|(x, _)| x == r).map(|(_, k)| *k);
        assert_eq!(kind("diseaseProcess"), Some(Kind::Finding));
        assert_eq!(kind("diseaseOnlyProcess"), Some(Kind::Finding));
        assert_eq!(kind("other"), None);
        assert_eq!(all.len(), RELATIONS.len() + 2);
        assert_eq!(
            close_under_subrelation(&BTreeMap::new()).len(),
            RELATIONS.len()
        );
    }

    #[test]
    fn drug_classes_reach_every_subclass() {
        let fact = |d: &str| DrugFact {
            drug: d.into(),
            relation: "adverseEffect".into(),
            value: "Myopathy".into(),
            file: String::new(),
        };
        let children = BTreeMap::from([
            ("Statin".to_string(), vec!["Simvastatin".to_string()]),
            (
                "Simvastatin".to_string(),
                vec!["SimvastatinTablet".to_string()],
            ),
        ]);
        let c = drug_classes(&[fact("Statin"), fact("Simvastatin")], &children);
        assert_eq!(c["SimvastatinTablet"], ["Simvastatin", "Statin"]);
        assert_eq!(c["Statin"], ["Statin"]);
        assert!(drug_classes(&[], &children).is_empty());
    }

    #[test]
    fn conditions_are_instances_not_classes() {
        let map = |pairs: &[(&str, &str)]| {
            let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (k, v) in pairs {
                m.entry(k.to_string()).or_default().push(v.to_string());
            }
            m
        };
        let instance_of = map(&[
            ("Cholera", "DiseaseOrSyndrome"),
            ("Delirium", "PsychologicalDysfunction"),
            ("Ouroboros", "Loop"),
        ]);
        let supers = map(&[
            ("PsychologicalDysfunction", "DiseaseOrSyndrome"),
            ("Myocarditis", "Inflammation"),
            ("Loop", "Loop"),
        ]);
        let sub = map(&[("AcuteCholera", "Cholera")]);
        assert!(is_condition("Cholera", &instance_of, &supers, &sub));
        assert!(is_condition("Delirium", &instance_of, &supers, &sub));
        assert!(is_condition("AcuteCholera", &instance_of, &supers, &sub));
        assert!(!is_condition("Myocarditis", &instance_of, &supers, &sub));
        assert!(!is_condition("Ouroboros", &instance_of, &supers, &sub));
        assert!(!is_condition("Unknown", &instance_of, &supers, &sub));
    }

    #[test]
    fn file_names_drop_directories() {
        assert_eq!(file_name("/a/b/Merge.kif"), "Merge.kif");
        assert_eq!(file_name("Merge.kif"), "Merge.kif");
    }
}
