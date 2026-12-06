use laravel::prelude::*;

use crate::pagasa;
use crate::places::{Coordinates, Places};
use crate::status::{self, Status};

#[laravel::query]
pub struct Location {
    #[validate(between(-90.0, 90.0))]
    lat: f64,
    #[validate(between(-180.0, 180.0))]
    lon: f64,
    #[default = 15.0]
    #[validate(between(1.0, 50.0))]
    radius: f64,
}

pub async fn show(Query(location): Query<Location>) -> laravel::Result<Json<Status>> {
    let products = pagasa::current_products().await.map_err(|error| {
        tracing::error!(%error, "couldn't read PAGASA's thunderstorm advisories");

        laravel::abort_with(502, "PAGASA's thunderstorm advisories are unavailable.")
    })?;

    let point = Coordinates {
        lat: location.lat,
        lon: location.lon,
    };

    Ok(Json(status::assess(
        &products,
        point,
        location.radius,
        laravel::now().timestamp(),
        Places::get(),
    )))
}
