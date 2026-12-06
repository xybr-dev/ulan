use laravel::testing::prelude::*;

fn production(app_url: &str) -> Application {
    app::testing::configure()
        .with_envs([("APP_ENV", "production"), ("APP_DEBUG", "false"), ("APP_URL", app_url)])
        .create()
}

fn on_cloud_address() -> Application {
    production("https://ulan-example.laravel.cloud")
}

fn on_own_domain() -> Application {
    production("https://ulan.example.com")
}

async fn is_served(app: &Application, host: &str) -> bool {
    let response = app.get("/api/status?lat=abc&lon=124.8").header("host", host).await;

    response.assert_bad_request();

    response.json()["errors"]["lat"].is_array()
}

async fn is_turned_away(app: &Application, host: &str) -> bool {
    let response = app.get("/api/status?lat=10.5&lon=124.8").header("host", host).await;

    response.assert_bad_request();

    response.json() == json!({ "message": "Bad Request" })
}

#[laravel::test(app = on_cloud_address)]
async fn only_the_host_in_app_url_is_answered(app: Application) {
    assert!(is_served(&app, "ulan-example.laravel.cloud").await);

    for host in [
        "ulan.example.com",
        "evil.example",
        "laravel.cloud",
        "ulan-example.laravel.cloud.evil.example",
    ] {
        assert!(is_turned_away(&app, host).await, "{host}");
    }
}

#[laravel::test(app = on_own_domain)]
async fn once_app_url_is_the_domain_the_default_address_is_turned_away(app: Application) {
    assert!(is_served(&app, "ulan.example.com").await);
    assert!(is_turned_away(&app, "ulan-example.laravel.cloud").await);
}

#[laravel::test(app = on_cloud_address)]
async fn the_health_check_answers_on_any_host(app: Application) {
    app.get("/up").header("host", "evil.example").await.assert_ok();
}
