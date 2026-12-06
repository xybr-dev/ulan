use laravel::testing::prelude::*;

// Cloud's default address as APP_URL, the way the first deployment was configured.
fn production() -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_ENV", "production"),
            ("APP_DEBUG", "false"),
            ("APP_URL", "https://ulan-example.laravel.cloud"),
        ])
        .create()
}

#[laravel::test(app = production)]
async fn the_custom_domain_is_served_whatever_app_url_says(app: Application) {
    app.get("/api/status?lat=abc&lon=124.8")
        .header("host", "ulan.example.com")
        .await
        .assert_bad_request()
        .assert_json_path("errors.lat.0", "The lat field must be a number.");
}

#[laravel::test(app = production)]
async fn any_other_host_is_turned_away_as_json(app: Application) {
    for host in [
        "ulan-example.laravel.cloud",
        "evil.example",
        "example.com",
        "ulan.example.com.evil.example",
    ] {
        app.get("/api/status?lat=10.5&lon=124.8")
            .header("host", host)
            .await
            .assert_bad_request()
            .assert_header("content-type", "application/json")
            .assert_json(json!({ "message": "Bad Request" }));
    }
}

#[laravel::test(app = production)]
async fn the_health_check_answers_on_any_host(app: Application) {
    app.get("/up")
        .header("host", "ulan-example.laravel.cloud")
        .await
        .assert_ok();
}
