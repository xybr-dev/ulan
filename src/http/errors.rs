use laravel::http::Response;
use laravel::prelude::*;
use serde_json::json;

/// This service only talks to scripts, so an error page becomes `{"message": "..."}` with the same status.
pub fn as_json(response: Response) -> Response {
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
