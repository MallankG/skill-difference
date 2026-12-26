//! Shows the page and answers its calls, on this computer only.
//!
//! Any website can send requests to a server on your computer, and any program
//! can connect to it. So each request must prove that it comes from our page:
//! the right `Host`, no foreign `Origin`, and a key that is new for each start.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::api;
use crate::app::{App, random_id};
use crate::error::{Code, Error, Result};

const KEY_HEADER: &str = "x-skill-difference-key";
/// Large enough for any skill file that the page can edit.
const MAX_BODY: usize = 4 * 1024 * 1024;

/// Only our own files may run or load, and no other page may show this one.
const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'self'; font-src 'self'; connect-src 'self'; \
    img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The finished page is part of the program, so there is nothing to install.
const INDEX: &str = include_str!("../ui/dist/index.html");
const SCRIPT: &[u8] = include_bytes!("../ui/dist/app.js");
const STYLE: &[u8] = include_bytes!("../ui/dist/app.css");
const FONT: &[u8] = include_bytes!("../ui/dist/geist.woff2");
const MONO_FONT: &[u8] = include_bytes!("../ui/dist/geist-mono.woff2");

/// A server that has its port, but does not answer yet.
pub struct Server {
    listener: TcpListener,
    shared: Arc<Shared>,
}

struct Shared {
    app: Arc<App>,
    key: String,
    port: u16,
}

impl Server {
    /// Takes a port. 0 lets the system choose a free one.
    pub async fn bind(app: Arc<App>, port: u16) -> Result<Self> {
        let failed = |error: std::io::Error| {
            let message = format!("Could not use port {port}: {error}. Try another --port.");
            Error::new(Code::Io, message)
        };
        let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        Ok(Self { listener, shared: Arc::new(Shared { app, key: new_key(), port }) })
    }

    /// The address to open. The key comes after `#`, which browsers keep to
    /// themselves, so it never appears in a request or a log.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/#key={}", self.shared.port, self.shared.key)
    }

    /// Answers requests until `stop` is done.
    pub async fn run(self, stop: impl Future<Output = ()> + Send + 'static) -> Result<()> {
        let router = Router::new().fallback(answer).with_state(self.shared);
        axum::serve(self.listener, router)
            .with_graceful_shutdown(stop)
            .await
            .map_err(|error| Error::new(Code::Io, format!("The server stopped: {error}")))
    }
}

fn new_key() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system can make random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn answer(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    if let Err(refused) = check_sender(request.headers(), shared.port) {
        return refused;
    }
    let path = request.uri().path().to_string();
    if request.method() == Method::GET {
        return page(&path);
    }
    let Some(name) = path.strip_prefix("/api/").filter(|_| request.method() == Method::POST) else {
        return refuse(StatusCode::METHOD_NOT_ALLOWED, "This address does not take that.");
    };
    if !has_key(request.headers(), &shared.key) {
        return refuse(StatusCode::UNAUTHORIZED, "Open Skill Difference again from the terminal.");
    }
    let Ok(body) = to_bytes(request.into_body(), MAX_BODY).await else {
        return refuse(StatusCode::PAYLOAD_TOO_LARGE, "This is more than 4 MB.");
    };
    call(shared.app.clone(), name.to_string(), body).await
}

async fn call(app: Arc<App>, name: String, body: Bytes) -> Response {
    respond(move || {
        let body = if body.is_empty() { json!({}) } else { serde_json::from_slice(&body)? };
        api::call(&app, &name, body)
    })
    .await
}

/// Does the work on a thread that is allowed to wait for disks and networks.
async fn respond(work: impl FnOnce() -> Result<Value> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => send_json(StatusCode::OK, &value),
        Ok(Err(error)) => send_json(status_of(error.code), &json!({ "error": as_json(&error) })),
        // A mistake of ours stopped the action. The server itself goes on.
        Err(_) => refuse_with(
            StatusCode::INTERNAL_SERVER_ERROR,
            "io",
            "Something went wrong inside Skill Difference. The terminal shows more.",
        ),
    }
}

/// Unlike `Error` itself, always has `details`.
fn as_json(error: &Error) -> Value {
    json!({
        "code": error.code,
        "message": error.message,
        "details": error.details,
        "needs": error.needs,
    })
}

fn status_of(code: Code) -> StatusCode {
    match code {
        Code::NotFound => StatusCode::NOT_FOUND,
        Code::Conflict | Code::NeedsConfirmation => StatusCode::CONFLICT,
        Code::Invalid | Code::Unsupported => StatusCode::BAD_REQUEST,
        Code::Network | Code::Git => StatusCode::BAD_GATEWAY,
        Code::Io | Code::Database => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// A website can point its own name at this computer. Its requests then reach
/// us, but the browser still writes that name in `Host`.
fn check_sender(headers: &HeaderMap, port: u16) -> std::result::Result<(), Response> {
    let own = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let host = single(headers, header::HOST.as_str());
    let Some(host) = host.filter(|host| own.iter().any(|own| own == host)) else {
        return Err(refuse(StatusCode::FORBIDDEN, "This address is not the one of this server."));
    };
    if headers.contains_key(header::ORIGIN)
        && single(headers, header::ORIGIN.as_str()) != Some(&format!("http://{host}"))
    {
        return Err(refuse(StatusCode::FORBIDDEN, "Another website sent this request."));
    }
    Ok(())
}

/// A header that is there exactly once.
fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}

fn has_key(headers: &HeaderMap, key: &str) -> bool {
    single(headers, KEY_HEADER).is_some_and(|given| is_same(given.as_bytes(), key.as_bytes()))
}

/// Always looks at every byte. Stopping at the first wrong one would take a
/// little less time, and that tells an attacker how much was right.
fn is_same(given: &[u8], key: &[u8]) -> bool {
    given.len() == key.len()
        && given.iter().zip(key).fold(0, |found, (one, other)| found | (one ^ other)) == 0
}

fn page(path: &str) -> Response {
    match path {
        "/" | "/index.html" => {
            // The page may add a style tag only if it carries this random word,
            // which is new in every answer.
            let nonce = random_id();
            let policy = CONTENT_POLICY
                .replace("style-src 'self'", &format!("style-src 'self' 'nonce-{nonce}'"));
            let mut response =
                send(StatusCode::OK, "text/html", INDEX.replace("STYLE_NONCE", &nonce).into());
            if let Ok(policy) = HeaderValue::from_str(&policy) {
                response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, policy);
            }
            response
        }
        "/app.js" => send(StatusCode::OK, "text/javascript", SCRIPT.into()),
        "/app.css" => send(StatusCode::OK, "text/css", STYLE.into()),
        "/geist.woff2" => send(StatusCode::OK, "font/woff2", FONT.into()),
        "/geist-mono.woff2" => send(StatusCode::OK, "font/woff2", MONO_FONT.into()),
        _ => send(StatusCode::NOT_FOUND, "text/plain", "There is nothing here.".into()),
    }
}

fn refuse(status: StatusCode, message: &str) -> Response {
    refuse_with(status, "invalid", message)
}

fn refuse_with(status: StatusCode, code: &str, message: &str) -> Response {
    let error = json!({ "code": code, "message": message, "details": [], "needs": [] });
    send_json(status, &json!({ "error": error }))
}

fn send_json(status: StatusCode, value: &Value) -> Response {
    send(status, "application/json", value.to_string().into())
}

fn send(status: StatusCode, kind: &str, body: Body) -> Response {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    if let Ok(kind) = HeaderValue::from_str(&format!("{kind}; charset=utf-8")) {
        headers.insert(header::CONTENT_TYPE, kind);
    }
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, CONTENT_POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_compared_completely() {
        assert!(is_same(b"abc", b"abc"));
        assert!(!is_same(b"abd", b"abc") && !is_same(b"ab", b"abc") && !is_same(b"", b"abc"));
        assert_eq!(new_key().len(), 64);
        assert_ne!(new_key(), new_key());
    }

    #[tokio::test]
    async fn a_panic_becomes_an_error() {
        let response = respond(|| panic!("a mistake")).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = to_bytes(response.into_body(), MAX_BODY).await.unwrap();
        let answer: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(answer["error"]["code"], "io");
    }
}
