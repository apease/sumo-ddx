//! The case file format shared by the corpus, the encoder and the evaluator.
//!
//! One JSON file per published case; `schema/case.schema.json` describes the
//! same format for tools outside Rust.

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The only schema version this crate reads.
pub const SCHEMA_VERSION: u32 = 1;

/// SPDX-style identifier for a work of the US federal government.
pub const US_GOVERNMENT_WORK: &str = "LicenseRef-US-Government-Work";

/// A published case with its source, licence and final diagnosis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub schema_version: u32,
    /// `<source kind>:<source id>`, for example `pmc:PMC1234567`.
    pub id: String,
    pub source: Source,
    pub license: License,
    /// ISO 8601 date the source was retrieved.
    pub retrieved: String,
    /// Case text up to, but not including, the first paragraph that names
    /// the final diagnosis. This is all the encoder may see.
    pub presentation: Vec<String>,
    /// The rest of the case section, which names the diagnosis.
    #[serde(default)]
    pub reveal: Vec<String>,
    pub final_diagnosis: FinalDiagnosis,
    /// Findings encoded in SUO-KIF; empty until the case is encoded.
    #[serde(default)]
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Where a case came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub kind: SourceKind,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub journal: Option<String>,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub doi: Option<String>,
    #[serde(default)]
    pub pmid: Option<String>,
    #[serde(default)]
    pub pmcid: Option<String>,
}

/// The corpus a case was collected from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Pmc,
    Synthetic,
}

impl SourceKind {
    /// The prefix this kind uses in [`Case::id`].
    pub fn prefix(self) -> &'static str {
        match self {
            SourceKind::Pmc => "pmc",
            SourceKind::Synthetic => "synthetic",
        }
    }
}

/// The licence a case is published under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct License {
    /// SPDX identifier, or [`US_GOVERNMENT_WORK`].
    pub spdx: String,
    pub url: String,
    /// Attribution line required by the licence.
    pub attribution: String,
}

impl License {
    /// True when the case text and an adaptation of it (our encoding) may
    /// both be published: public domain, CC0, or a CC BY licence without a
    /// NoDerivatives term.
    pub fn is_publishable(&self) -> bool {
        let id = self.spdx.as_str();
        id == US_GOVERNMENT_WORK
            || id == "CC0-1.0"
            || (id.starts_with("CC-BY-") && !id.contains("-ND-") && !id.ends_with("-ND"))
    }

    /// True when the licence forbids commercial use; such cases are never
    /// merged into SUMO.
    pub fn is_non_commercial(&self) -> bool {
        self.spdx.starts_with("CC-BY-NC")
    }
}

/// The diagnosis the source reports, mapped to SUMO.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalDiagnosis {
    /// SUMO `DiseaseOrSyndrome` instances.
    pub sumo: Vec<String>,
    #[serde(default)]
    pub icd10: Vec<String>,
    /// The diagnosis as the source states it.
    pub stated: String,
    /// MeSH major topics, when the source is indexed in PubMed.
    #[serde(default)]
    pub mesh_major: Vec<String>,
    /// How the diagnosis was identified, for example `title+mesh`.
    pub basis: String,
    /// True once a person has checked the diagnosis and the reveal split.
    pub reviewed: bool,
}

/// One encoded case fact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub kif: String,
    pub status: FindingStatus,
    /// The presentation sentence the fact was taken from.
    #[serde(default)]
    pub sentence: Option<String>,
}

/// Whether a finding was observed or explicitly ruled out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingStatus {
    Present,
    Absent,
}

/// Why a case cannot be loaded.
#[derive(Debug, Error)]
pub enum CaseError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("malformed case JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported schema version {0}")]
    SchemaVersion(u32),
    #[error("id {id:?} does not start with {prefix:?}")]
    IdPrefix { id: String, prefix: &'static str },
    #[error("licence {0:?} does not allow the case and its encoding to be published")]
    NotPublishable(String),
    #[error("the presentation is empty")]
    EmptyPresentation,
    #[error("no SUMO term for the final diagnosis")]
    NoDiagnosis,
    #[error("the presentation names the final diagnosis {0:?}")]
    DiagnosisLeak(String),
}

impl Case {
    /// Parse and validate a case from JSON text.
    pub fn from_json(text: &str) -> Result<Self, CaseError> {
        let case: Case = serde_json::from_str(text)?;
        case.validate()?;
        Ok(case)
    }

    /// Read and validate a case file.
    pub fn load(path: &Path) -> Result<Self, CaseError> {
        let text = std::fs::read_to_string(path).map_err(|source| CaseError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_json(&text)
    }

    /// Every case file in a corpus: `root/<source>/*.json`, sorted.
    pub fn corpus_files(root: &Path) -> Result<Vec<std::path::PathBuf>, CaseError> {
        let io = |path: &Path| {
            let path = path.display().to_string();
            move |source| CaseError::Io { path, source }
        };
        let mut out = Vec::new();
        for sub in std::fs::read_dir(root).map_err(io(root))? {
            let sub = sub.map_err(io(root))?.path();
            if !sub.is_dir() {
                continue;
            }
            for f in std::fs::read_dir(&sub).map_err(io(&sub))? {
                let f = f.map_err(io(&sub))?.path();
                if f.extension().is_some_and(|e| e == "json") {
                    out.push(f);
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Read and validate every case in a corpus.
    pub fn load_corpus(root: &Path) -> Result<Vec<Self>, CaseError> {
        Self::corpus_files(root)?
            .iter()
            .map(|p| Self::load(p))
            .collect()
    }

    /// Check the invariants the evaluator relies on.
    pub fn validate(&self) -> Result<(), CaseError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(CaseError::SchemaVersion(self.schema_version));
        }
        let prefix = self.source.kind.prefix();
        if self.id.split_once(':').map(|(p, _)| p) != Some(prefix) {
            return Err(CaseError::IdPrefix {
                id: self.id.clone(),
                prefix,
            });
        }
        if !self.license.is_publishable() {
            return Err(CaseError::NotPublishable(self.license.spdx.clone()));
        }
        if self.presentation.iter().all(|p| p.trim().is_empty()) {
            return Err(CaseError::EmptyPresentation);
        }
        if self.final_diagnosis.sumo.is_empty() {
            return Err(CaseError::NoDiagnosis);
        }
        let stated = self.final_diagnosis.stated.to_lowercase();
        if !stated.is_empty()
            && self
                .presentation
                .iter()
                .any(|p| p.to_lowercase().contains(&stated))
        {
            return Err(CaseError::DiagnosisLeak(
                self.final_diagnosis.stated.clone(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Case {
        Case {
            schema_version: SCHEMA_VERSION,
            id: "pmc:PMC1".into(),
            source: Source {
                kind: SourceKind::Pmc,
                url: "https://pmc.ncbi.nlm.nih.gov/articles/PMC1/".into(),
                title: "A case".into(),
                authors: vec!["Doe J".into()],
                journal: None,
                year: Some(2024),
                doi: None,
                pmid: Some("1".into()),
                pmcid: Some("PMC1".into()),
            },
            license: License {
                spdx: "CC-BY-4.0".into(),
                url: "https://creativecommons.org/licenses/by/4.0/".into(),
                attribution: "Doe J. A case. 2024.".into(),
            },
            retrieved: "2026-12-26".into(),
            presentation: vec!["A 30-year-old traveller had fever.".into()],
            reveal: vec!["A blood smear showed malaria.".into()],
            final_diagnosis: FinalDiagnosis {
                sumo: vec!["Malaria".into()],
                icd10: vec!["B54".into()],
                stated: "malaria".into(),
                mesh_major: vec!["Malaria, Falciparum".into()],
                basis: "title+mesh".into(),
                reviewed: false,
            },
            findings: vec![],
            notes: vec![],
        }
    }

    #[test]
    fn valid_case_round_trips() {
        let case = sample();
        let text = serde_json::to_string(&case).unwrap();
        assert_eq!(Case::from_json(&text).unwrap(), case);
    }

    #[test]
    fn publishable_licences() {
        let mut lic = sample().license;
        for ok in [
            "CC0-1.0",
            "CC-BY-4.0",
            "CC-BY-SA-4.0",
            "CC-BY-NC-4.0",
            "CC-BY-NC-SA-3.0",
            US_GOVERNMENT_WORK,
        ] {
            lic.spdx = ok.into();
            assert!(lic.is_publishable(), "{ok}");
        }
        for bad in ["CC-BY-ND-4.0", "CC-BY-NC-ND-4.0", "LicenseRef-Unknown", ""] {
            lic.spdx = bad.into();
            assert!(!lic.is_publishable(), "{bad}");
        }
    }

    #[test]
    fn non_commercial_flag() {
        let mut lic = sample().license;
        assert!(!lic.is_non_commercial());
        lic.spdx = "CC-BY-NC-SA-4.0".into();
        assert!(lic.is_non_commercial());
    }

    #[test]
    fn rejects_no_derivatives() {
        let mut case = sample();
        case.license.spdx = "CC-BY-NC-ND-4.0".into();
        assert!(matches!(case.validate(), Err(CaseError::NotPublishable(_))));
    }

    #[test]
    fn rejects_empty_presentation() {
        let mut case = sample();
        case.presentation = vec!["  ".into()];
        assert!(matches!(case.validate(), Err(CaseError::EmptyPresentation)));
        case.presentation.clear();
        assert!(matches!(case.validate(), Err(CaseError::EmptyPresentation)));
    }

    #[test]
    fn rejects_diagnosis_in_presentation() {
        let mut case = sample();
        case.presentation.push("He was treated for Malaria.".into());
        assert!(matches!(case.validate(), Err(CaseError::DiagnosisLeak(_))));
    }

    #[test]
    fn rejects_missing_diagnosis_and_bad_prefix() {
        let mut case = sample();
        case.final_diagnosis.sumo.clear();
        assert!(matches!(case.validate(), Err(CaseError::NoDiagnosis)));
        let mut case = sample();
        case.id = "synthetic:1".into();
        assert!(matches!(case.validate(), Err(CaseError::IdPrefix { .. })));
    }

    #[test]
    fn rejects_unknown_fields_and_versions() {
        let mut value = serde_json::to_value(sample()).unwrap();
        value["extra"] = serde_json::json!(1);
        assert!(matches!(
            Case::from_json(&value.to_string()),
            Err(CaseError::Json(_))
        ));
        let mut case = sample();
        case.schema_version = 2;
        assert!(matches!(case.validate(), Err(CaseError::SchemaVersion(2))));
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(matches!(Case::from_json("{"), Err(CaseError::Json(_))));
    }
}
