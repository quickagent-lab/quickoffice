use crate::{ast::Document, ooxml, ops};
use axum::{
    Json, Router,
    body::Bytes,
    extract::DefaultBodyLimit,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
struct Error(anyhow::Error);
impl From<anyhow::Error> for Error {
    fn from(e: anyhow::Error) -> Self {
        Self(e)
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error":self.0.to_string()})),
        )
            .into_response()
    }
}

async fn work<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(anyhow::Error::from)?
        .map_err(Into::into)
}
async fn parse(body: Bytes) -> Result<Json<Document>, Error> {
    Ok(Json(work(move || ooxml::parse(&body)).await?))
}
async fn export(Json(doc): Json<Document>) -> Result<impl IntoResponse, Error> {
    let data = work(move || ooxml::export(&doc)).await?;
    Ok((
        [
            (header::CONTENT_TYPE, DOCX),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"document.docx\"",
            ),
        ],
        data,
    ))
}
async fn create(Json(mut doc): Json<Document>) -> Result<impl IntoResponse, Error> {
    doc.preserved_package_base64 = None;
    export(Json(doc)).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Replace {
    doc: Document,
    query: String,
    replacement: String,
    #[serde(default)]
    case_sensitive: bool,
    #[serde(default)]
    dry_run: bool,
}
async fn apply(Json(mut r): Json<Replace>) -> Result<impl IntoResponse, Error> {
    let (doc, count) = work(move || {
        let count = ops::replace(
            &mut r.doc,
            &r.query,
            &r.replacement,
            r.case_sensitive,
            r.dry_run,
        )?;
        Ok((r.doc, count))
    })
    .await?;
    Ok(Json(json!({"doc":doc,"matches":count})))
}
async fn export_pdf(Json(body): Json<serde_json::Value>) -> Result<Response, Error> {
    let (data, engine, pages) = work(move || {
        let mut args: crate::typeset::ExportTypesetArgs = serde_json::from_value(body)?;
        let mut doc = if let Some(d) = args.document.take() {
            d
        } else {
            Document {
                title: args.title.clone().unwrap_or_else(|| Document::default().title),
                blocks: std::mem::take(&mut args.blocks),
                ..Document::default()
            }
        };
        doc.preserved_package_base64 = None;
        let engine = match args.engine {
            crate::typeset::EngineSelection::Typst => crate::typeset::Engine::Typst,
            _ => crate::typeset::Engine::Latex,
        };
        let opts = crate::typeset::RenderOptions {
            profile: args.profile,
            style: args.style.normalized(),
            include_toc: args.include_toc,
            extra_blocks: args.extra_blocks.clone(),
        };
        let res = crate::typeset::render_pdf_bytes(
            &doc,
            &opts.extra_blocks,
            &opts,
            engine,
            args.timeout_seconds,
        )?;
        Ok((res.pdf_bytes, engine.as_str(), res.page_count))
    })
    .await?;
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"document.pdf\"",
        )
        .header("x-typeset-engine", engine);
    if let Some(p) = pages {
        builder = builder.header("x-page-count", p.to_string());
    }
    Ok(builder
        .body(axum::body::Body::from(data))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()))
}
async fn fonts() -> Json<Vec<String>> {
    let names = tokio::task::spawn_blocking(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db.faces()
            .flat_map(|f| f.families.iter().map(|(n, _)| n.clone()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    })
    .await
    .unwrap_or_default();
    Json(names)
}
pub fn router() -> Router {
    Router::new()
        .route(
            "/api/health",
            get(|| async { Json(json!({"ok":true,"version":1})) }),
        )
        .route("/api/docx/parse", post(parse))
        .route("/api/docx/export", post(export))
        .route("/api/docx/export_pdf", post(export_pdf))
        .route("/api/docx/create", post(create))
        .route("/api/docx/apply", post(apply))
        .route("/api/apply", post(apply))
        .route("/api/fonts", get(fonts))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
}
async fn listener(bind: &str, port: Option<&str>) -> anyhow::Result<tokio::net::TcpListener> {
    if let Ok(address) = bind.parse::<std::net::SocketAddr>() {
        // QuickAgent sets BIND to a complete socket address, including the port.
        return Ok(tokio::net::TcpListener::bind(address).await?);
    }
    let port = port.unwrap_or("8081").parse::<u16>()?;
    Ok(tokio::net::TcpListener::bind((bind, port)).await?)
}

pub async fn serve() -> anyhow::Result<()> {
    let bind = std::env::var("BIND").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("PORT").ok();
    let listener = listener(&bind, port.as_deref()).await?;
    eprintln!("word-server listening on {}", listener.local_addr()?);
    axum::serve(listener, router()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::listener;

    #[tokio::test]
    async fn accepts_quickagent_socket_address_and_standalone_host_port() -> anyhow::Result<()> {
        for bind in ["127.0.0.1:0", "127.0.0.1"] {
            let addr = listener(bind, Some("0")).await?.local_addr()?;
            assert!(addr.ip().is_loopback());
            assert_ne!(addr.port(), 0);
        }
        assert!(listener("127.0.0.1", Some("not-a-port")).await.is_err());
        Ok(())
    }
}
