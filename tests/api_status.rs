use app::places::Places;
use laravel::cache;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

const LIVE: &str = include_str!("fixtures/visprsd-2026-12-06.html");
const PAGASA: &str = "pagasa.dost.gov.ph/*";

// 2:00 PM in the Philippines, eight minutes after Advisory No. 7 was issued.
fn afternoon(app: &Application) {
    app.travel_to("2026-12-06T06:00:00Z".parse::<Timestamp>().unwrap());
}

fn hilongos() -> String {
    let point = Places::get().find("Leyte", "Hilongos").unwrap().centroid;

    format!("/api/status?lat={}&lon={}", point.lat, point.lon)
}

#[laravel::test]
async fn it_reports_the_status_for_a_location(app: Application) {
    let _http = client::fake().with(PAGASA, LIVE);
    afternoon(&app);

    app.get(hilongos())
        .await
        .assert_ok()
        .assert_json_path("level", "raining")
        .assert_json_path("experienced.0.name", "Hilongos")
        .assert_json_path("experienced.0.window.to", "2026-12-06T15:52:00+08:00")
        .assert_json_path("as_of", "2026-12-06T14:00:00+08:00")
        .assert_json_path("radius_km", 15.0)
        .assert_json_path(
            "summary",
            "Rain now in Hilongos, may persist until 3:52 PM. Also nearby: Bato (6 km).",
        );
}

#[laravel::test]
async fn it_reuses_the_fetched_page_for_two_minutes(app: Application) {
    let http = client::fake().with(PAGASA, LIVE);
    afternoon(&app);

    app.get(hilongos()).await.assert_ok();
    app.get(hilongos()).await.assert_ok();
    http.assert_sent_count(1);

    app.travel(3.minutes());
    app.get(hilongos()).await.assert_ok();
    http.assert_sent_count(2);
}

#[laravel::test]
async fn it_requires_a_latitude_and_longitude(app: Application) {
    let http = client::fake().with(PAGASA, LIVE);

    app.get("/api/status").await.assert_bad_request();
    app.get("/api/status?lat=10.5").await.assert_bad_request();
    app.get("/api/status?lat=10.5&lon=").await.assert_bad_request();

    http.assert_nothing_sent();
}

#[laravel::test]
async fn it_rejects_coordinates_outside_the_globe(app: Application) {
    let _http = client::fake().with(PAGASA, LIVE);

    app.get("/api/status?lat=91&lon=124.8").await.assert_bad_request();
    app.get("/api/status?lat=10.5&lon=-181").await.assert_bad_request();
    app.get("/api/status?lat=north&lon=124.8").await.assert_bad_request();
}

#[laravel::test]
async fn it_takes_a_radius_and_falls_back_when_it_is_out_of_range(app: Application) {
    let _http = client::fake().with(PAGASA, LIVE);
    afternoon(&app);

    app.get("/api/status?lat=10.5487&lon=124.79707&radius=5")
        .await
        .assert_ok()
        .assert_json_path("radius_km", 5.0)
        .assert_json_path("level", "watch");

    app.get("/api/status?lat=10.5487&lon=124.79707&radius=500")
        .await
        .assert_ok()
        .assert_json_path("radius_km", 15.0)
        .assert_json_path("level", "nearby");
}

#[laravel::test]
async fn it_answers_502_when_pagasa_is_unreachable(app: Application) {
    let _http = client::fake().with(PAGASA, client::failed_connection());

    app.get(hilongos())
        .await
        .assert_status(502)
        .assert_json_path("message", "PAGASA's thunderstorm advisories are unavailable.");
}

#[laravel::test]
async fn it_tries_twice_before_giving_up_on_a_server_error(app: Application) {
    let http = client::fake().with(PAGASA, 503);

    app.get(hilongos()).await.assert_status(502);

    http.assert_sent_count(2);
}

#[laravel::test]
async fn it_answers_502_and_caches_nothing_when_the_page_has_changed(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(PAGASA, "<html><body>Redesigned</body></html>");

    app.get(hilongos()).await.assert_status(502);

    assert!(!cache::has("pagasa:visprsd").await?);
    assert!(cache::has("pagasa:visprsd:failure").await?);

    Ok(())
}

#[laravel::test]
async fn it_leaves_pagasa_alone_for_a_while_after_a_failure(app: Application) {
    let http = client::fake().with(PAGASA, client::failed_connection());
    afternoon(&app);

    app.get(hilongos()).await.assert_status(502);
    let sent = http.sent().len();
    app.get(hilongos())
        .await
        .assert_status(502)
        .assert_json_path("message", "PAGASA's thunderstorm advisories are unavailable.");

    http.assert_sent_count(sent);
}

#[laravel::test]
async fn it_tries_pagasa_again_once_the_failure_has_been_forgotten(app: Application) {
    let http = client::fake().with(PAGASA, client::failed_connection());
    afternoon(&app);

    app.get(hilongos()).await.assert_status(502);
    let sent = http.sent().len();

    app.travel(46.seconds());
    app.get(hilongos()).await.assert_status(502);

    assert!(http.sent().len() > sent);
}
