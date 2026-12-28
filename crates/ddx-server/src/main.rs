//! `ddx-server`: the research UI. It serves a case form, the ranked
//! differential with every score term and the stored proofs behind it, the
//! next findings to check, and a JSON API, from a compiled findings matrix.
//! It binds to localhost by default and stores nothing it is sent.
//! Research use only.

mod analyze;
mod html;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use ddx_engine::case::Case;
use ddx_engine::matrix::{Matrix, MATRIX_VERSION};
use serde::Deserialize;

use analyze::{analyze, Analysis, Engine};
use html::Example;

const USAGE: &str =
    "usage: ddx-server [--matrix build/matrix.json] [--corpus corpus] [--bind 127.0.0.1:8080]";

struct Args {
    matrix: PathBuf,
    corpus: Option<PathBuf>,
    bind: SocketAddr,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        matrix: "build/matrix.json".into(),
        corpus: Some("corpus".into()),
        bind: SocketAddr::from(([127, 0, 0, 1], 8080)),
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--matrix" => args.matrix = value()?.into(),
            "--corpus" => args.corpus = Some(value()?.into()),
            "--no-corpus" => args.corpus = None,
            "--bind" => args.bind = value()?.parse().map_err(|e| format!("--bind: {e}"))?,
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
        }
    }
    Ok(args)
}

/// One example per ICD-10 chapter from each corpus source, labelled without
/// the diagnosis.
fn examples(corpus: &std::path::Path) -> Result<Vec<Example>, String> {
    let cases = Case::load_corpus(corpus).map_err(|e| e.to_string())?;
    let mut first: BTreeMap<(String, char), &Case> = BTreeMap::new();
    for c in &cases {
        let chapter = c
            .final_diagnosis
            .icd10
            .iter()
            .filter_map(|code| code.chars().next())
            .min()
            .unwrap_or('?');
        let source = c.source.kind.prefix().to_string();
        first.entry((source, chapter)).or_insert(c);
    }
    Ok(first
        .into_iter()
        .map(|((source, chapter), c)| Example {
            id: c.id.clone(),
            label: format!("{source}, chapter {chapter}: {}", c.id),
            presentation: c.presentation.join("\n\n"),
            diagnosis: c.final_diagnosis.sumo.first().cloned().unwrap_or_default(),
        })
        .collect())
}

struct App {
    engine: Engine,
    examples: Vec<Example>,
}

#[derive(Deserialize)]
struct ExampleQuery {
    example: Option<String>,
}

#[derive(Deserialize)]
struct CaseForm {
    presentation: String,
    #[serde(default)]
    example: String,
}

#[derive(Deserialize)]
struct RankRequest {
    presentation: String,
}

async fn home(State(app): State<Arc<App>>, Query(q): Query<ExampleQuery>) -> Html<String> {
    let example = q
        .example
        .as_deref()
        .and_then(|id| app.examples.iter().find(|e| e.id == id));
    Html(html::home(
        example.map_or("", |e| e.presentation.as_str()),
        example.map_or("", |e| e.id.as_str()),
        &app.examples,
    ))
}

async fn rank_form(State(app): State<Arc<App>>, Form(f): Form<CaseForm>) -> Html<String> {
    let example = app
        .examples
        .iter()
        .find(|e| e.id == f.example && e.presentation == f.presentation);
    let a = analyze(&app.engine, &f.presentation);
    Html(html::results(&f.presentation, example, &app.examples, &a))
}

async fn rank_api(State(app): State<Arc<App>>, Json(r): Json<RankRequest>) -> Json<Analysis> {
    Json(analyze(&app.engine, &r.presentation))
}

fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(home).post(rank_form))
        .route("/api/rank", post(rank_api))
        .with_state(app)
}

async fn run(args: Args) -> Result<(), String> {
    let text = std::fs::read_to_string(&args.matrix)
        .map_err(|e| format!("{}: {e}", args.matrix.display()))?;
    let matrix: Matrix = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if matrix.matrix_version != MATRIX_VERSION {
        return Err(format!(
            "{} is matrix version {}, this build reads {MATRIX_VERSION}; rebuild it with ddx-compile",
            args.matrix.display(),
            matrix.matrix_version
        ));
    }
    let examples = match &args.corpus {
        Some(dir) => examples(dir)?,
        None => vec![],
    };
    eprintln!(
        "{} conditions, {} rows, {} examples; research use only",
        matrix.conditions.len(),
        matrix.rows.len(),
        examples.len()
    );
    let app = Arc::new(App {
        engine: Engine::new(matrix),
        examples,
    });
    let listener = tokio::net::TcpListener::bind(args.bind)
        .await
        .map_err(|e| format!("{}: {e}", args.bind))?;
    eprintln!("listening on http://{}", args.bind);
    axum::serve(listener, router(app))
        .await
        .map_err(|e| e.to_string())
}

#[tokio::main]
async fn main() -> ExitCode {
    let result = match parse_args() {
        Ok(args) => run(args).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
