//! Case findings read by nl2kif-rs: its translation of a presentation, one
//! formula per sentence, read back as the facts the matrix knows about the
//! patient.
//!
//! nl2kif-rs runs once over a corpus with `translate --discourse --kif-out`:
//! [`input`] writes each case as a line `--- ID` and its sentences, so that
//! nl2kif-rs names the case's person with the constant ID in every formula
//! about them, and [`read`] reads the `.kif` file back. A formula gives a fact
//! for each of these about the patient, stated or under a negation:
//!
//! - `(attribute P T)`: [`Shape::Attribute`], as are `(instance P Woman)` and
//!   the like for the patient's sex;
//! - `(instance ?X T)` with `(experiencer ?X P)`, `(part ?X P)` or
//!   `(located ?X P)`: [`Shape::Process`], [`Shape::Part`], [`Shape::Located`].
//!
//! A fact inside one `not` is absent, inside two present again. Facts inside
//! an implication or a disjunction are not read: neither states that the
//! patient has them. Facts about anyone else (a relative, "her father") are
//! not the patient's.

use std::collections::{BTreeMap, HashMap};

use crate::case::{Finding, FindingStatus};
use crate::extract::sentences;
use crate::facts::{Fact, Shape};

/// The classes of a person whose sex the class states.
const FEMALE: &[&str] = &["Woman", "Girl", "HumanFemale"];
const MALE: &[&str] = &["Man", "Boy", "HumanMale"];

/// The constant nl2kif-rs is to use for a case's person: `Case` and the
/// case id with every character that may not stand in a SUO-KIF constant
/// replaced by `_` ("pmc:PMC10024955" -> "Case_pmc_PMC10024955").
pub fn patient_id(case_id: &str) -> String {
    let tail: String = case_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("Case_{tail}")
}

/// One case to read: its id and its presentation paragraphs.
pub struct CaseText<'a> {
    pub id: &'a str,
    pub presentation: &'a [String],
}

/// The input for `nl2kif translate --discourse`: each case as a line
/// `--- ID` and then its sentences, one per line. Returns the text and, in
/// order, the case id of each sentence line and the sentence, which is how
/// [`read`] matches nl2kif-rs's numbered sentences to cases.
pub fn input(cases: &[CaseText]) -> (String, Vec<(String, String)>) {
    let mut text = String::new();
    let mut order = Vec::new();
    for case in cases {
        text.push_str(&format!("--- {}\n", patient_id(case.id)));
        for paragraph in case.presentation {
            for sentence in sentences(paragraph) {
                let line = sentence.replace(['\t', '\n', '\r'], " ");
                if line.trim().is_empty() {
                    continue;
                }
                text.push_str(&line);
                text.push('\n');
                order.push((case.id.to_string(), line));
            }
        }
    }
    (text, order)
}

/// What nl2kif-rs made of one case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    /// The facts about the patient, one per fact; a fact found both present
    /// and absent is present, as in [`crate::extract::extract`].
    pub findings: Vec<Finding>,
    /// The sentences nl2kif-rs did not translate, in order.
    pub untranslated: Vec<String>,
    /// The sentences it translated only after dropping words it does not
    /// know (`--drop-modifiers`), in order: the translation says nothing of
    /// what the dropped words named.
    pub shortened: Vec<String>,
    /// The sentences of `untranslated` and `shortened` together, in order:
    /// those whose facts are not all in the translations.
    pub untranslated_or_shortened: Vec<String>,
    /// How many sentences it translated.
    pub translated: usize,
}

/// The comment nl2kif-rs's `--drop-modifiers` writes before a translation
/// made after dropping words.
const DROPPED: &str = "; not translated (words the lexicon does not know):";

/// Read nl2kif-rs's `--kif-out` file back, given the sentence order
/// [`input`] returned. Returns each case's reading by case id.
pub fn read(kif_out: &str, order: &[(String, String)]) -> BTreeMap<String, Reading> {
    let mut out: BTreeMap<String, Reading> = BTreeMap::new();
    let mut found: BTreeMap<String, BTreeMap<Fact, Finding>> = BTreeMap::new();
    let mut current: Option<usize> = None;
    let mut has_formula = false;
    let mut dropped = false;
    let finish = |current: Option<usize>,
                  has_formula: bool,
                  dropped: bool,
                  out: &mut BTreeMap<String, Reading>| {
        if let Some((case, sentence)) = current.and_then(|n| order.get(n)) {
            let reading = out.entry(case.clone()).or_default();
            if has_formula {
                reading.translated += 1;
                if dropped {
                    reading.shortened.push(sentence.clone());
                    reading.untranslated_or_shortened.push(sentence.clone());
                }
            } else {
                reading.untranslated.push(sentence.clone());
                reading.untranslated_or_shortened.push(sentence.clone());
            }
        }
    };
    for line in kif_out.lines() {
        if let Some(rest) = line.strip_prefix("; sentence ") {
            finish(current, has_formula, dropped, &mut out);
            current = rest
                .split(':')
                .next()
                .and_then(|n| n.trim().parse::<usize>().ok())
                .map(|n| n - 1);
            has_formula = false;
            dropped = false;
            continue;
        }
        if line.starts_with(DROPPED) {
            dropped = true;
            continue;
        }
        if !line.starts_with('(') {
            continue;
        }
        let Some((case, sentence)) = current.and_then(|n| order.get(n)) else {
            continue;
        };
        has_formula = true;
        let Some(term) = parse(line) else { continue };
        let patient = patient_id(case);
        let facts = found.entry(case.clone()).or_default();
        for (fact, status) in patient_facts(&term, &patient) {
            let finding = facts.entry(fact.clone()).or_insert_with(|| Finding {
                kif: fact.kif(),
                status,
                sentence: Some(sentence.clone()),
            });
            if status == FindingStatus::Present && finding.status == FindingStatus::Absent {
                finding.status = FindingStatus::Present;
                finding.sentence = Some(sentence.clone());
            }
        }
    }
    finish(current, has_formula, dropped, &mut out);
    for (case, facts) in found {
        out.entry(case).or_default().findings = facts.into_values().collect();
    }
    out
}

/// A SUO-KIF term: an atom or a list.
#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    Atom(String),
    List(Vec<Term>),
}

impl Term {
    fn atom(&self) -> Option<&str> {
        match self {
            Term::Atom(a) => Some(a),
            Term::List(_) => None,
        }
    }
}

/// Parse one SUO-KIF formula; `None` if it is not one well-formed term.
pub fn parse(text: &str) -> Option<Term> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' || c == ')' {
            tokens.push(c.to_string());
            chars.next();
        } else if c == '"' {
            let mut s = String::from('"');
            chars.next();
            for d in chars.by_ref() {
                s.push(d);
                if d == '"' {
                    break;
                }
            }
            tokens.push(s);
        } else {
            let mut s = String::new();
            while let Some(&d) = chars.peek() {
                if d.is_whitespace() || d == '(' || d == ')' {
                    break;
                }
                s.push(d);
                chars.next();
            }
            tokens.push(s);
        }
    }
    let mut at = 0;
    let term = term_at(&tokens, &mut at)?;
    (at == tokens.len()).then_some(term)
}

fn term_at(tokens: &[String], at: &mut usize) -> Option<Term> {
    let token = tokens.get(*at)?;
    *at += 1;
    match token.as_str() {
        "(" => {
            let mut items = Vec::new();
            while tokens.get(*at)? != ")" {
                items.push(term_at(tokens, at)?);
            }
            *at += 1;
            Some(Term::List(items))
        }
        ")" => None,
        atom => Some(Term::Atom(atom.to_string())),
    }
}

/// The facts a formula states about `patient`, with whether each is present
/// or ruled out.
pub fn patient_facts(term: &Term, patient: &str) -> Vec<(Fact, FindingStatus)> {
    let mut out = Vec::new();
    walk(term, patient, false, &HashMap::new(), &mut out);
    let mut unique: Vec<(Fact, FindingStatus)> = Vec::new();
    for item in out {
        if !unique.contains(&item) {
            unique.push(item);
        }
    }
    unique
}

/// Walk a formula: `and`, `exists` and `holdsDuring` pass through, `not`
/// flips the status, and the atoms of each conjunction are read with the
/// classes its `instance` atoms (and the enclosing ones) give its variables.
fn walk(
    term: &Term,
    patient: &str,
    negated: bool,
    classes: &HashMap<String, String>,
    out: &mut Vec<(Fact, FindingStatus)>,
) {
    let Term::List(items) = term else { return };
    let Some(head) = items.first().and_then(Term::atom) else {
        return;
    };
    match head {
        "and" => {
            let mut scope = classes.clone();
            for item in &items[1..] {
                if let Term::List(atom) = item {
                    if let [Term::Atom(rel), Term::Atom(var), Term::Atom(cls)] = atom.as_slice() {
                        if rel == "instance" && var.starts_with('?') {
                            scope.insert(var.clone(), cls.clone());
                        }
                    }
                }
            }
            for item in &items[1..] {
                walk(item, patient, negated, &scope, out);
            }
        }
        "exists" if items.len() == 3 => walk(&items[2], patient, negated, classes, out),
        "holdsDuring" if items.len() == 3 => walk(&items[2], patient, negated, classes, out),
        "not" if items.len() == 2 => walk(&items[1], patient, !negated, classes, out),
        _ => {
            let status = if negated {
                FindingStatus::Absent
            } else {
                FindingStatus::Present
            };
            if let Some(fact) = atom_fact(items, patient, classes) {
                out.push((fact, status));
            }
        }
    }
}

/// The fact one atom states about `patient`, if any.
fn atom_fact(items: &[Term], patient: &str, classes: &HashMap<String, String>) -> Option<Fact> {
    let [Term::Atom(rel), Term::Atom(first), Term::Atom(second)] = items else {
        return None;
    };
    let fact = |shape, term: &str| {
        Some(Fact {
            shape,
            term: term.to_string(),
        })
    };
    match rel.as_str() {
        "attribute" if first == patient && !second.starts_with('?') => {
            fact(Shape::Attribute, second)
        }
        "instance" if first == patient && FEMALE.contains(&second.as_str()) => {
            fact(Shape::Attribute, "Female")
        }
        "instance" if first == patient && MALE.contains(&second.as_str()) => {
            fact(Shape::Attribute, "Male")
        }
        "experiencer" | "part" | "located" if second == patient => {
            let cls = classes.get(first)?;
            let shape = match rel.as_str() {
                "experiencer" => Shape::Process,
                "part" => Shape::Part,
                _ => Shape::Located,
            };
            fact(shape, cls)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(kif: &str) -> Vec<(String, FindingStatus)> {
        patient_facts(&parse(kif).unwrap(), "Case_x")
            .into_iter()
            .map(|(f, s)| (f.kif(), s))
            .collect()
    }

    #[test]
    fn patient_ids_are_constants() {
        assert_eq!(patient_id("pmc:PMC10024955"), "Case_pmc_PMC10024955");
        assert_eq!(
            patient_id("synthetic:pitfall-missed-pe"),
            "Case_synthetic_pitfall-missed-pe"
        );
    }

    #[test]
    fn stated_and_ruled_out_findings() {
        let found = facts("(exists (?C) (and (instance Case_x Woman) (instance ?C Coughing) (experiencer ?C Case_x) (attribute Case_x Fever) (not (exists (?P) (and (instance ?P ChestPain) (experiencer ?P Case_x))))))");
        assert!(found.contains(&(
            Fact {
                shape: Shape::Attribute,
                term: "Female".into()
            }
            .kif(),
            FindingStatus::Present
        )));
        assert!(found.contains(&(
            Fact {
                shape: Shape::Process,
                term: "Coughing".into()
            }
            .kif(),
            FindingStatus::Present
        )));
        assert!(found.contains(&(
            Fact {
                shape: Shape::Attribute,
                term: "Fever".into()
            }
            .kif(),
            FindingStatus::Present
        )));
        assert!(found.contains(&(
            Fact {
                shape: Shape::Process,
                term: "ChestPain".into()
            }
            .kif(),
            FindingStatus::Absent
        )));
    }

    #[test]
    fn located_part_and_duration() {
        let found = facts("(exists (?S ?T) (and (instance ?S Salmonella) (located ?S Case_x) (instance ?T TimeInterval) (holdsDuring ?T (attribute Case_x Rash))))");
        assert!(found.contains(&(
            Fact {
                shape: Shape::Located,
                term: "Salmonella".into()
            }
            .kif(),
            FindingStatus::Present
        )));
        assert!(found.contains(&(
            Fact {
                shape: Shape::Attribute,
                term: "Rash".into()
            }
            .kif(),
            FindingStatus::Present
        )));
    }

    #[test]
    fn not_the_patient_and_not_asserted() {
        // a relative's finding, and findings under an implication or a disjunction
        assert!(facts("(exists (?F) (and (instance Case_x Woman) (instance ?F Human) (father Case_x ?F) (attribute ?F HighBloodPressure)))").iter().all(|(k, _)| !k.contains("HighBloodPressure")));
        assert!(facts("(=> (attribute Case_x Fever) (attribute Case_x Rash))").is_empty());
        assert!(facts("(or (attribute Case_x Fever) (attribute Case_x Rash))").is_empty());
    }

    #[test]
    fn reads_a_kif_out_file() {
        let cases = [
            ("a", vec!["A woman has a fever. Glorp the wug.".to_string()]),
            ("b", vec!["A man has a cough.".to_string()]),
        ];
        let texts: Vec<CaseText> = cases
            .iter()
            .map(|(id, p)| CaseText {
                id,
                presentation: p,
            })
            .collect();
        let (text, order) = input(&texts);
        assert_eq!(
            text,
            "--- Case_a\nA woman has a fever.\nGlorp the wug.\n--- Case_b\nA man has a cough.\n"
        );
        let kif = "; sentence 1: A woman has a fever.\n(and (instance Case_a Woman) (attribute Case_a Fever))\n\n; sentence 2: Glorp the wug.\n; no translation: not in the lexicon: Glorp\n\n; sentence 3: A man has a cough.\n(exists (?C) (and (instance Case_b Man) (instance ?C Coughing) (experiencer ?C Case_b)))\n";
        let read = read(kif, &order);
        assert_eq!(read["a"].translated, 1);
        assert_eq!(read["a"].untranslated, vec!["Glorp the wug.".to_string()]);
        assert_eq!(read["a"].findings.len(), 2);
        assert_eq!(read["b"].findings.len(), 2);
        assert!(read["a"].shortened.is_empty());
        assert_eq!(read["a"].untranslated_or_shortened, read["a"].untranslated);
        assert_eq!(
            read["a"]
                .findings
                .iter()
                .find(|f| f.kif.contains("Fever"))
                .unwrap()
                .sentence
                .as_deref(),
            Some("A woman has a fever.")
        );
    }

    #[test]
    fn a_sentence_translated_after_dropping_words_is_shortened() {
        let order = vec![
            (
                "a".to_string(),
                "She had fever, zorbs and chills.".to_string(),
            ),
            ("a".to_string(), "She had a rash.".to_string()),
        ];
        let kif = "; sentence 1: She had fever, zorbs and chills.\n; the case's patient: Case_a\n; not translated (words the lexicon does not know): \", zorbs\"\n(attribute Case_a Fever)\n\n; sentence 2: She had a rash.\n(attribute Case_a Rash)\n";
        let read = read(kif, &order);
        assert_eq!(read["a"].translated, 2);
        assert!(read["a"].untranslated.is_empty());
        assert_eq!(
            read["a"].shortened,
            vec!["She had fever, zorbs and chills.".to_string()]
        );
        assert_eq!(read["a"].untranslated_or_shortened, read["a"].shortened);
    }
}
