use laravel::prelude::*;

use crate::http::handlers::status;

pub fn routes(route: &mut Router) {
    route.get("/status", status::show);

    route.fallback(async || laravel::abort(404));
}
