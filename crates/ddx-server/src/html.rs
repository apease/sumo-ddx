//! Server-rendered pages. Every page carries the research-only statement
//! before any input.

use std::fmt::Write;

use ddx_engine::drugs::DrugNote;

use crate::analyze::Analysis;

/// An example case offered on the form: its id, a label that does not name
/// the diagnosis, its presentation, and its final diagnosis.
pub struct Example {
    pub id: String,
    pub label: String,
    pub presentation: String,
    pub diagnosis: String,
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

const STYLE: &str = "body{font-family:system-ui,sans-serif;max-width:60rem;margin:1.5rem auto;padding:0 1rem;line-height:1.45;color:#1d1d1f}
.notice{border:1px solid #b45309;background:#fff7ed;padding:.6rem .9rem;border-radius:6px}
textarea{width:100%;min-height:12rem;font:inherit}
table{border-collapse:collapse;width:100%;margin:.4rem 0 1rem}th,td{border-bottom:1px solid #ddd;padding:.25rem .4rem;text-align:left;vertical-align:top}
td.num{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}
.pos{color:#166534}.neg{color:#991b1b}code{font-size:.85em}
details{margin:.2rem 0}summary{cursor:pointer}pre{white-space:pre-wrap;font-size:.8em;background:#f5f5f5;padding:.4rem}
h3{margin-bottom:.2rem}.muted{color:#666}";

const NOTICE: &str = "<p class=\"notice\"><strong>Research use only.</strong> This program studies how far \
a formal ontology (SUMO) can support diagnostic reasoning. It is not a medical device, gives no medical \
advice, and must not be used to diagnose or treat anyone. Enter only published case text, never real \
patient data. Nothing you enter is stored.</p>";

fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{STYLE}</style></head>\
         <body><h1>sumo-ddx</h1>{NOTICE}{body}</body></html>",
        escape(title)
    )
}

/// The case form, with `text` in the box and `examples` to load.
pub fn form(text: &str, example: &str, examples: &[Example]) -> String {
    let mut w = String::new();
    let _ = write!(
        w,
        "<form method=\"post\" action=\"/\"><p><label for=\"presentation\">Case presentation</label></p>\
         <textarea id=\"presentation\" name=\"presentation\">{}</textarea>\
         <input type=\"hidden\" name=\"example\" value=\"{}\"><p><button type=\"submit\">Rank</button></p></form>",
        escape(text),
        escape(example)
    );
    if !examples.is_empty() {
        let _ = write!(
            w,
            "<form method=\"get\" action=\"/\"><p><label for=\"example\">Or load a published case</label> \
             <select id=\"example\" name=\"example\">"
        );
        for e in examples {
            let selected = if e.id == example { " selected" } else { "" };
            let _ = write!(
                w,
                "<option value=\"{}\"{selected}>{}</option>",
                escape(&e.id),
                escape(&e.label)
            );
        }
        let _ = write!(
            w,
            "</select> <button type=\"submit\">Load</button></p></form>"
        );
    }
    w
}

fn drug_line(n: &DrugNote) -> String {
    match n {
        DrugNote::AdverseEffect {
            drug, via, effect, ..
        } => format!(
            "{} is an adverse effect of {} (stated of <code>{}</code>): a drug-induced alternative",
            escape(effect),
            escape(drug),
            escape(via)
        ),
        DrugNote::Contraindicated { drug, other } => {
            format!(
                "{} and {} are contraindicated together",
                escape(drug),
                escape(other)
            )
        }
        DrugNote::SharedEnzyme {
            inhibitor,
            drug,
            enzyme,
        } => format!(
            "{} inhibits {}, which metabolizes {}",
            escape(inhibitor),
            escape(enzyme),
            escape(drug)
        ),
    }
}

/// The form, then the analysis of what was entered.
pub fn results(
    text: &str,
    example: Option<&Example>,
    examples: &[Example],
    a: &Analysis,
) -> String {
    let mut w = form(text, example.map_or("", |e| e.id.as_str()), examples);

    let _ = write!(w, "<h2>Facts read from the text</h2>");
    if a.facts.is_empty() {
        let _ = write!(
            w,
            "<p>No finding, site or pathogen SUMO names was found in the text.</p>"
        );
    } else {
        let _ = write!(w, "<table><tr><th>Fact</th><th></th><th>Sentence</th></tr>");
        for f in &a.facts {
            let (class, status) = if f.present {
                ("pos", "present")
            } else {
                ("neg", "absent")
            };
            let _ = write!(
                w,
                "<tr><td>{}<br><code class=\"muted\">{}</code></td><td class=\"{class}\">{status}</td><td>{}</td></tr>",
                escape(&f.name),
                escape(&f.kif),
                escape(f.sentence.as_deref().unwrap_or(""))
            );
        }
        let _ = write!(w, "</table>");
    }

    if !a.drugs.is_empty() {
        let _ = write!(
            w,
            "<h2>Medication check</h2><p>Drugs named: {}.</p>",
            escape(&a.drugs.join(", "))
        );
        if a.drug_notes.is_empty() {
            let _ = write!(
                w,
                "<p>No adverse effect matches a finding, and no interaction is known.</p>"
            );
        } else {
            let _ = write!(w, "<ul>");
            for n in &a.drug_notes {
                let _ = write!(w, "<li>{}</li>", drug_line(n));
            }
            let _ = write!(w, "</ul>");
        }
    }

    if !a.questions.is_empty() {
        let _ = write!(
            w,
            "<h2>Next findings to check</h2><p class=\"muted\">The findings whose answer is expected to \
             tell the leading candidates apart best. SUMO does not yet link a test to the findings it \
             reveals, so these are findings, not tests.</p><table><tr><th>Finding</th>\
             <th>Chance present</th><th>Expected gain (bits)</th></tr>"
        );
        for q in &a.questions {
            let _ = write!(
                w,
                "<tr><td>{}<br><code class=\"muted\">{}</code></td><td class=\"num\">{:.0}%</td><td class=\"num\">{:.2}</td></tr>",
                escape(&q.name),
                escape(&q.kif),
                q.p_present * 100.0,
                q.gain
            );
        }
        let _ = write!(w, "</table>");
    }

    let _ = write!(
        w,
        "<h2>Differential</h2><p class=\"muted\">{} conditions share at least one fact with the case; \
         the top {} are shown. A score is the sum of the terms below it.</p>",
        a.candidates,
        a.ranked.len()
    );
    for (i, c) in a.ranked.iter().enumerate() {
        let codes = if c.icd10.is_empty() {
            String::new()
        } else {
            format!(", ICD-10 {}", escape(&c.icd10.join(", ")))
        };
        let mark = match example {
            Some(e) if e.diagnosis == c.condition => " <strong>(final diagnosis)</strong>",
            _ => "",
        };
        let _ = write!(
            w,
            "<h3>{}. {} <code>{}</code>{mark}</h3><p class=\"muted\">score {:.2}{codes}</p>\
             <table><tr><th>Weight</th><th>Fact</th><th>Why</th><th>What SUMO says</th></tr>",
            i + 1,
            escape(&c.name),
            escape(&c.condition),
            c.score
        );
        for t in &c.terms {
            let mut what = String::new();
            if let Some(r) = &t.row {
                let band = r
                    .band
                    .as_deref()
                    .map(|b| format!(" {}", escape(b)))
                    .unwrap_or_default();
                let _ = write!(
                    what,
                    "<code>{}</code>{band}, {}",
                    escape(&r.relation),
                    escape(&r.basis)
                );
                if let Some(k) = &r.kif {
                    let _ = write!(what, "<br><code class=\"muted\">{}</code>", escape(k));
                }
                if let Some(status) = &r.proof_status {
                    let verdict = match r.proof_verdict {
                        Some(v) => format!("{} ({})", escape(v), escape(status)),
                        None => escape(status),
                    };
                    if r.proof_steps.is_empty() {
                        let _ = write!(what, "<br>patient-level proof: {verdict}");
                    } else {
                        let _ = write!(
                            what,
                            "<details><summary>patient-level proof: {} ({} steps)</summary><pre>{}</pre></details>",
                            verdict,
                            r.proof_steps.len(),
                            escape(&r.proof_steps.join("\n"))
                        );
                    }
                }
            }
            let _ = write!(
                w,
                "<tr><td class=\"num\">{:+.2}</td><td>{}</td><td>{}</td><td>{what}</td></tr>",
                t.weight,
                escape(&t.name),
                t.why
            );
        }
        let _ = write!(w, "</table>");
    }
    if let Some(e) = example {
        let shown = a.ranked.iter().any(|c| c.condition == e.diagnosis);
        let _ = write!(
            w,
            "<h2>Final diagnosis of this case</h2><p><code>{}</code>{}</p>",
            escape(&e.diagnosis),
            if shown {
                ""
            } else {
                " (not among the candidates shown)"
            }
        );
    }
    page("sumo-ddx", &w)
}

/// The empty form.
pub fn home(text: &str, example: &str, examples: &[Example]) -> String {
    page("sumo-ddx", &form(text, example, examples))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup() {
        assert_eq!(
            escape("<a href=\"x\">&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
        );
        assert_eq!(escape(""), "");
    }

    #[test]
    fn every_page_carries_the_notice() {
        assert!(home("", "", &[]).contains("Research use only"));
        let a = Analysis {
            facts: vec![],
            candidates: 0,
            ranked: vec![],
            questions: vec![],
            drugs: vec![],
            drug_notes: vec![],
        };
        let r = results("<script>", None, &[], &a);
        assert!(r.contains("Research use only"));
        assert!(!r.contains("<script>"));
    }

    #[test]
    fn shows_the_proof_verdict_beside_the_raw_status() {
        use crate::analyze::{CandidateOut, RowOut, TermOut};
        let a = Analysis {
            facts: vec![],
            candidates: 1,
            ranked: vec![CandidateOut {
                condition: "ChronicGout".into(),
                name: "chronic gout".into(),
                icd10: vec![],
                score: 0.0,
                terms: vec![TermOut {
                    weight: 0.0,
                    name: "joint".into(),
                    why: "not mentioned",
                    row: Some(RowOut {
                        relation: "diseaseSite".into(),
                        band: None,
                        basis: "inherited from Gout".into(),
                        kif: None,
                        proof_status: Some("Timeout".into()),
                        proof_verdict: Some("not entailed through inheritance"),
                        proof_steps: vec![],
                    }),
                }],
            }],
            questions: vec![],
            drugs: vec![],
            drug_notes: vec![],
        };
        let r = results("", None, &[], &a);
        assert!(r.contains("patient-level proof: not entailed through inheritance (Timeout)"));
    }
}
