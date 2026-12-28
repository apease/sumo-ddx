//! Lexical extraction of case findings: the English names of matrix values,
//! found in a presentation, with negation cues deciding present or absent.
//!
//! This is the baseline the nl2kif-rs path is measured against; it reads
//! no grammar, only word boundaries and a fixed list of cues.

use std::collections::BTreeMap;

use crate::case::{Finding, FindingStatus};
use crate::facts::{Fact, Shape};
use crate::matrix::Matrix;

/// Names shorter than this are not matched.
const MIN_NAME: usize = 3;

/// Words that, earlier in the same clause, mark a finding as ruled out.
const NEGATION_CUES: &[&str] = &[
    "no",
    "not",
    "nor",
    "denied",
    "denies",
    "deny",
    "denying",
    "without",
    "negative for",
    "absence of",
    "free of",
    "ruled out",
];

/// Words that, anywhere in the same clause, say a part or finding was
/// examined and normal; such a mention gives no fact.
const NORMAL_CUES: &[&str] = &[
    "normal",
    "clear",
    "unremarkable",
    "intact",
    "soft",
    "nontender",
    "non-tender",
    "within normal limits",
];

/// Words that end a clause, and so the reach of a negation cue.
const CLAUSE_BREAKS: &[&str] = &[" but ", " however", " although ", " except ", " though "];

const FEMALE: &[&str] = &["woman", "female", "girl", "lady"];
const MALE: &[&str] = &["man", "male", "boy", "gentleman"];

/// English names of the facts a case can report.
#[derive(Debug, Clone, Default)]
pub struct Lexicon {
    /// Lower-case name -> fact, longest names first.
    entries: Vec<(String, Fact)>,
}

impl Lexicon {
    /// Every labelled value of a matrix row that has a patient-level fact.
    pub fn from_matrix(matrix: &Matrix) -> Self {
        let mut by_name: BTreeMap<String, Fact> = BTreeMap::new();
        for row in &matrix.rows {
            let Some(fact) = Fact::of_row(row) else {
                continue;
            };
            for name in matrix.labels.get(&row.value).into_iter().flatten() {
                let name = without_article(&name.to_lowercase());
                if name.len() >= MIN_NAME {
                    by_name.entry(name).or_insert_with(|| fact.clone());
                }
            }
        }
        let mut entries: Vec<_> = by_name.into_iter().collect();
        entries.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        Lexicon { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A name without a leading article: SUMO writes some `termFormat`s as noun
/// phrases ("a fever") that a case never uses in that form.
fn without_article(name: &str) -> String {
    ["a ", "an ", "the "]
        .iter()
        .find_map(|a| name.strip_prefix(a))
        .unwrap_or(name)
        .to_string()
}

/// Byte offsets of whole-word occurrences of `word` in `text`, allowing a
/// plural `s` or `es`.
fn word_hits(text: &str, word: &str) -> Vec<(usize, usize)> {
    let letter_before = |i: usize| {
        text[..i]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    };
    let letter_at = |i: usize| text[i..].chars().next().is_some_and(char::is_alphanumeric);
    let step = word.chars().next().map_or(1, char::len_utf8);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(off) = text[from..].find(word) {
        let start = from + off;
        from = start + step;
        if letter_before(start) {
            continue;
        }
        let end = start + word.len();
        let end = if !letter_at(end) {
            end
        } else if text[end..].starts_with("es") && !letter_at(end + 2) {
            end + 2
        } else if text[end..].starts_with('s') && !letter_at(end + 1) {
            end + 1
        } else {
            continue;
        };
        out.push((start, end));
    }
    out
}

const CLAUSE_PUNCTUATION: [char; 6] = [',', ';', ':', '.', '(', ')'];

/// The byte range of the clause of `text` that contains `at`.
fn clause(text: &str, at: usize) -> (usize, usize) {
    let (before, after) = text.split_at(at);
    let start = before.rfind(CLAUSE_PUNCTUATION).map(|i| i + 1).unwrap_or(0);
    let start = CLAUSE_BREAKS
        .iter()
        .filter_map(|b| before.rfind(b).map(|i| i + b.len()))
        .fold(start, usize::max);
    let end = after.find(CLAUSE_PUNCTUATION).unwrap_or(after.len());
    let end = CLAUSE_BREAKS
        .iter()
        .filter_map(|b| after.find(b))
        .fold(end, usize::min);
    (start, at + end)
}

fn any_word(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| !word_hits(text, w).is_empty())
}

/// Whether a negation cue occurs before `at` in its clause.
fn negated(text: &str, at: usize) -> bool {
    let (start, _) = clause(text, at);
    any_word(&text[start..at], NEGATION_CUES)
}

/// Whether the clause containing `at` calls what it mentions normal.
fn normal(text: &str, at: usize) -> bool {
    let (start, end) = clause(text, at);
    any_word(&text[start..end], NORMAL_CUES)
}

/// Split a paragraph into sentences at `.`, `?` or `!` followed by a space
/// and an upper-case letter or digit.
pub fn sentences(paragraph: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = paragraph.char_indices().collect();
    for w in chars.windows(3) {
        let [(i, a), (_, b), (_, c)] = [w[0], w[1], w[2]];
        if matches!(a, '.' | '?' | '!') && b == ' ' && (c.is_uppercase() || c.is_ascii_digit()) {
            out.push(paragraph[start..=i].trim());
            start = i + 1;
        }
    }
    let rest = paragraph[start..].trim();
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// The findings `lexicon` finds in `presentation`, one per fact, each with
/// the first sentence it was found in. A fact found both present and absent
/// is present: a later sentence reporting it outweighs an earlier denial.
pub fn extract(presentation: &[String], lexicon: &Lexicon) -> Vec<Finding> {
    let mut found: BTreeMap<Fact, Finding> = BTreeMap::new();
    let mut sex: Option<(&str, &str)> = None;
    for paragraph in presentation {
        for sentence in sentences(paragraph) {
            let text = sentence.to_lowercase();
            let mut taken: Vec<(usize, usize)> = Vec::new();
            for (name, fact) in &lexicon.entries {
                for (s, e) in word_hits(&text, name) {
                    if taken.iter().any(|&(ts, te)| s < te && ts < e) {
                        continue;
                    }
                    taken.push((s, e));
                    if normal(&text, s) {
                        continue;
                    }
                    let status = if negated(&text, s) {
                        FindingStatus::Absent
                    } else {
                        FindingStatus::Present
                    };
                    let finding = found.entry(fact.clone()).or_insert_with(|| Finding {
                        kif: fact.kif(),
                        status,
                        sentence: Some(sentence.to_string()),
                    });
                    if status == FindingStatus::Present && finding.status == FindingStatus::Absent {
                        finding.status = FindingStatus::Present;
                        finding.sentence = Some(sentence.to_string());
                    }
                }
            }
            if sex.is_none() {
                if any_word(&text, FEMALE) {
                    sex = Some(("Female", sentence));
                } else if any_word(&text, MALE) {
                    sex = Some(("Male", sentence));
                }
            }
        }
    }
    let mut out: Vec<Finding> = found.into_values().collect();
    if let Some((term, sentence)) = sex {
        out.push(Finding {
            kif: Fact {
                shape: Shape::Attribute,
                term: term.to_string(),
            }
            .kif(),
            status: FindingStatus::Present,
            sentence: Some(sentence.to_string()),
        });
    }
    out
}

/// The terms of `names` (term -> English names) that `presentation` names
/// outside a negated clause.
pub fn named_terms(
    presentation: &[String],
    names: &BTreeMap<String, Vec<String>>,
) -> std::collections::BTreeSet<String> {
    let mut entries: Vec<(String, &String)> = names
        .iter()
        .flat_map(|(t, ns)| {
            ns.iter()
                .map(move |n| (without_article(&n.to_lowercase()), t))
        })
        .filter(|(n, _)| n.len() >= MIN_NAME)
        .collect();
    entries.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
    let mut out = std::collections::BTreeSet::new();
    for paragraph in presentation {
        for sentence in sentences(paragraph) {
            let text = sentence.to_lowercase();
            let mut taken: Vec<(usize, usize)> = Vec::new();
            for (name, term) in &entries {
                for (s, e) in word_hits(&text, name) {
                    if taken.iter().any(|&(ts, te)| s < te && ts < e) {
                        continue;
                    }
                    taken.push((s, e));
                    if !negated(&text, s) {
                        out.insert((*term).clone());
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{Basis, Kind, Row, MATRIX_VERSION};

    fn lexicon(entries: &[(&str, Kind, &str, &str)]) -> Lexicon {
        let rows = entries
            .iter()
            .map(|(value, kind, relation, _)| Row {
                condition: "C".into(),
                kind: *kind,
                relation: relation.to_string(),
                value: value.to_string(),
                basis: Basis::Inherited { from: "P".into() },
                band: None,
                proof: None,
            })
            .collect();
        let labels = entries
            .iter()
            .map(|(value, _, _, name)| (value.to_string(), vec![name.to_string()]))
            .collect();
        Lexicon::from_matrix(&Matrix {
            matrix_version: MATRIX_VERSION,
            sumo_revision: None,
            files: vec![],
            conditions: vec![],
            rows,
            labels,
            drug_facts: vec![],
            drug_classes: BTreeMap::new(),
        })
    }

    fn statuses(text: &str, lex: &Lexicon) -> Vec<(String, FindingStatus)> {
        extract(&[text.to_string()], lex)
            .into_iter()
            .map(|f| (f.kif, f.status))
            .collect()
    }

    fn lex() -> Lexicon {
        lexicon(&[
            ("Fever", Kind::Finding, "diseaseSymptom", "a fever"),
            ("Diarrhea", Kind::Finding, "diseaseSymptom", "diarrhea"),
            ("Lung", Kind::Site, "diseaseSite", "lung"),
            ("Ear", Kind::Site, "diseaseSite", "ear"),
            (
                "YellowFever",
                Kind::Finding,
                "diseaseSymptom",
                "yellow fever",
            ),
        ])
    }

    #[test]
    fn finds_whole_words_and_plurals() {
        let got = statuses("Both lungs were affected; she had fever.", &lex());
        assert!(got.contains(&(
            "(exists (?X) (and (instance ?X Lung) (part ?X DdxPatient)))".into(),
            FindingStatus::Present
        )));
        assert!(got.contains(&(
            "(attribute DdxPatient Fever)".into(),
            FindingStatus::Present
        )));
        assert!(statuses("He was nearly blind.", &lex()).is_empty());
    }

    #[test]
    fn negation_reaches_to_the_end_of_the_clause() {
        let got = statuses("She denied fever or diarrhea, but had lung pain.", &lex());
        assert!(got.contains(&("(attribute DdxPatient Fever)".into(), FindingStatus::Absent)));
        assert!(got.contains(&(
            "(attribute DdxPatient Diarrhea)".into(),
            FindingStatus::Absent
        )));
        assert!(got
            .iter()
            .any(|(k, s)| k.contains("Lung") && *s == FindingStatus::Present));
    }

    #[test]
    fn normal_findings_give_no_fact() {
        assert!(statuses("The lungs were clear, and she had no rash.", &lex()).is_empty());
        let got = statuses("Lungs were normal; she had fever.", &lex());
        assert_eq!(
            got,
            [(
                "(attribute DdxPatient Fever)".to_string(),
                FindingStatus::Present
            )]
        );
    }

    #[test]
    fn clauses_end_at_punctuation_and_breaks() {
        let t = "no fever, lung pain but ear ache.";
        assert_eq!(&t[clause(t, 3).0..clause(t, 3).1], "no fever");
        let at = t.find("ear").unwrap();
        assert_eq!(&t[clause(t, at).0..clause(t, at).1], "ear ache");
    }

    #[test]
    fn present_outweighs_an_earlier_denial() {
        let got = statuses("No fever at first. Fever began on day 3.", &lex());
        assert_eq!(
            got,
            [(
                "(attribute DdxPatient Fever)".to_string(),
                FindingStatus::Present
            )]
        );
    }

    #[test]
    fn longer_names_win() {
        let got = statuses("A history of yellow fever.", &lex());
        assert_eq!(got.len(), 1);
        assert!(got[0].0.contains("YellowFever"));
    }

    #[test]
    fn articles_are_dropped_from_names() {
        assert_eq!(without_article("a fever"), "fever");
        assert_eq!(without_article("the plague"), "plague");
        assert_eq!(without_article("anemia"), "anemia");
        assert_eq!(without_article("an"), "an");
    }

    #[test]
    fn named_terms_skip_negated_mentions() {
        let names = BTreeMap::from([
            ("Warfarin".to_string(), vec!["warfarin".to_string()]),
            ("Simvastatin".to_string(), vec!["simvastatin".to_string()]),
            ("Aspirin".to_string(), vec!["aspirin".to_string()]),
        ]);
        let got = named_terms(
            &["She took warfarin and simvastatin. She denied aspirin use.".to_string()],
            &names,
        );
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            ["Simvastatin", "Warfarin"]
        );
        assert!(named_terms(&[], &names).is_empty());
    }

    #[test]
    fn records_sex_once() {
        let got = statuses("A 40-year-old woman. Her husband, a man of 50.", &lex());
        assert_eq!(
            got,
            [(
                "(attribute DdxPatient Female)".to_string(),
                FindingStatus::Present
            )]
        );
    }

    #[test]
    fn non_ascii_text() {
        let got = statuses(
            "T\u{e9}t\u{e9} had fever of 39\u{b0}C and \u{e9}ar pain.",
            &lex(),
        );
        assert_eq!(got.len(), 1);
        assert_eq!(word_hits("\u{e9} \u{e9}", "\u{e9}"), [(0, 2), (3, 5)]);
        assert!(word_hits("\u{e9}\u{e9}", "\u{e9}").is_empty());
    }

    #[test]
    fn empty_inputs() {
        assert!(extract(&[], &lex()).is_empty());
        assert!(statuses("fever", &Lexicon::default()).is_empty());
        assert!(statuses("", &lex()).is_empty());
    }

    #[test]
    fn splits_sentences() {
        assert_eq!(
            sentences("He had fever. It was 39 C. 2 days later, e.g. on Monday, it fell."),
            [
                "He had fever.",
                "It was 39 C.",
                "2 days later, e.g. on Monday, it fell."
            ]
        );
    }
}
