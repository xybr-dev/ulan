use laravel::Error;
use laravel::http::{Request, Response};
use laravel::prelude::*;
use serde_json::json;

/// Logs why a request was rejected, then answers it as JSON.
pub fn respond(response: Response, error: &Error, request: &Request) -> Response {
    if response.status().is_client_error() {
        log_rejection(&response, error, request);
    }

    as_json(response)
}

// The query string is left out because it holds the caller's location; the rest is escaped because callers choose it.
fn log_rejection(response: &Response, error: &Error, request: &Request) {
    tracing::warn!(
        status = response.status().as_u16(),
        method = %request.method(),
        path = ?request.path(),
        host = ?request.host(),
        reason = ?error.to_string(),
        "request rejected"
    );
}

/// This service only talks to scripts, so an error page becomes `{"message": "..."}` with the same status.
fn as_json(response: Response) -> Response {
    let status = response.status();
    let is_error_page = (status.is_client_error() || status.is_server_error())
        && response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/html"));

    if !is_error_page {
        return response;
    }

    let message = status.canonical_reason().unwrap_or("Error");
    let mut json = Response::new((status, Json(json!({ "message": message }))));

    for (name, value) in response.headers() {
        if name != "content-type" && name != "content-length" {
            json.headers_mut().append(name.clone(), value.clone());
        }
    }

    json
}
