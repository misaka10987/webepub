use crate::lifetime::Activity;
use crate::{book::Book, view};
use anyhow::Result;
use axum::{
    Router,
    body::Bytes,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, StatusCode, header::*},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};
use tracing::error;

struct Reader {
    book: Book,
    index: String,
    chapters: Vec<view::Chapter>,
}
type Shared = Arc<Reader>;

pub fn router(
    book: Book,
    allow_remote: bool,
    timeout: Option<Duration>,
) -> Result<(Router, impl Future<Output = ()>)> {
    let reader = Arc::new(Reader {
        index: view::index(&book)?,
        chapters: view::chapters(&book)?,
        book,
    });
    let activity = Activity::new(timeout);
    let app = Router::new()
        .route(
            "/",
            get(|State(r): State<Shared>| async move { Html(r.index.clone()) }),
        )
        .route(
            "/favicon.svg",
            get(|| async {
                (
                    [(CONTENT_TYPE, "image/svg+xml")],
                    include_str!("../asset/icon.svg"),
                )
            }),
        )
        .route("/search", get(search))
        .route("/book/{*path}", get(resource))
        .route("/_alive", get(|| async { StatusCode::NO_CONTENT }))
        .route("/_leave/{id}", axum::routing::post(leave))
        .layer(axum::Extension(activity.clone()))
        .with_state(reader)
        .layer(middleware::from_fn_with_state(
            (activity.clone(), allow_remote),
            secure,
        ));
    Ok((app, activity.shutdown()))
}

async fn leave(
    axum::Extension(activity): axum::Extension<Activity>,
    Path(id): Path<String>,
) -> StatusCode {
    activity.leave(&id);
    StatusCode::NO_CONTENT
}

async fn secure(
    State((activity, allow_remote)): State<(Activity, bool)>,
    req: Request,
    next: Next,
) -> Response {
    activity.request();
    let mut response = next.run(req).await;
    let script = activity.track(&mut response).await;
    let policy = format!(
        "default-src 'none'; img-src 'self' data:; media-src 'self' data:; \
        font-src 'self' data:; style-src 'self' 'unsafe-inline'; form-action 'self'; \
        base-uri 'self'; frame-ancestors 'none'; {script}"
    );
    let h = response.headers_mut();
    if !allow_remote {
        h.insert(CONTENT_SECURITY_POLICY, policy.parse().unwrap());
    }
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Options {
    key: String,
    print: String,
}
async fn search(
    State(reader): State<Shared>,
    Query(q): Query<Options>,
) -> Result<Html<String>, StatusCode> {
    tokio::task::spawn_blocking(move || Html(view::search(&reader.chapters, &q.key)))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
async fn resource(
    State(reader): State<Shared>,
    Path(path): Path<String>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let file = reader.book.files.get(&path).ok_or(StatusCode::NOT_FOUND)?;
    if file.html() || file.mime == "image/svg+xml" {
        let content = view::document(&reader.book, &path, q.print == "true").map_err(|e| {
            error!(%path,%e,"render failed");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
        // Preserve XML semantics (CDATA styles and self-closing tags). Fall
        // back to HTML for mislabeled or malformed XHTML in older books.
        if file.mime == "application/xhtml+xml"
            && roxmltree::Document::parse_with_options(
                &content,
                roxmltree::ParsingOptions {
                    allow_dtd: true,
                    ..Default::default()
                },
            )
            .is_ok_and(|doc| {
                doc.root_element()
                    .has_tag_name(("http://www.w3.org/1999/xhtml", "html"))
            })
        {
            return Ok((
                [(CONTENT_TYPE, "application/xhtml+xml; charset=utf-8")],
                content,
            )
                .into_response());
        }
        if file.html() {
            return Ok(Html(content).into_response());
        }
        return Ok(([(CONTENT_TYPE, "image/svg+xml")], content).into_response());
    }
    if file.mime == "text/css" {
        let css =
            std::str::from_utf8(&file.data).map_err(|_| StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
        return Ok(([(CONTENT_TYPE, "text/css; charset=utf-8")], view::css(css)).into_response());
    }
    let mut response = serve_bytes(file.data.clone(), &headers);
    response.headers_mut().insert(
        CONTENT_TYPE,
        file.mime
            .parse()
            .map_err(|_| StatusCode::UNSUPPORTED_MEDIA_TYPE)?,
    );
    Ok(response)
}

fn serve_bytes(data: Bytes, headers: &HeaderMap) -> Response {
    let size = data.len();
    let mut response = data.clone().into_response();
    if let Some(value) = headers.get(RANGE).and_then(|v| v.to_str().ok()) {
        match http_range_header::parse_range_header(value).and_then(|r| r.validate(size as u64)) {
            Ok(ranges) if ranges.len() == 1 && size > 0 => {
                let (a, b) = ranges[0].clone().into_inner();
                response = (
                    StatusCode::PARTIAL_CONTENT,
                    [(CONTENT_RANGE, format!("bytes {a}-{b}/{size}"))],
                    data.slice(a as usize..=b as usize),
                )
                    .into_response();
            }
            Err(_) => {
                return (
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    [(CONTENT_RANGE, format!("bytes */{size}"))],
                )
                    .into_response();
            }
            _ => {}
        }
    }
    response
        .headers_mut()
        .insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response
}
