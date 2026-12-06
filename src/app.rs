use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::http::errors;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_routing(|routing, _| {
            routing.api(routes::api::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.trust_hosts(["ulan.example.com"]);
        })
        .with_errors(|errors, _| {
            errors.respond(|response, _error, _request| errors::as_json(response));
        })
}

pub fn create() -> Application {
    configure().create()
}
