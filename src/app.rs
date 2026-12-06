use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::http::errors;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_routing(|routing, _| {
            routing.api(routes::api::routes).health("/up");
        })
        .with_errors(|errors, _| {
            errors.respond(errors::respond);
        })
}

pub fn create() -> Application {
    configure().create()
}
