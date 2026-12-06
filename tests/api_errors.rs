use laravel::testing::prelude::*;

#[laravel::test]
async fn a_path_outside_the_api_answers_json(app: Application) {
    app.get("/status?lat=10.5&lon=124.8")
        .await
        .assert_not_found()
        .assert_header("content-type", "application/json")
        .assert_json(json!({ "message": "Not Found" }));

    app.get("/")
        .await
        .assert_not_found()
        .assert_json(json!({ "message": "Not Found" }));
}

#[laravel::test]
async fn an_unknown_api_path_answers_json(app: Application) {
    app.get("/api/nothing")
        .await
        .assert_not_found()
        .assert_json(json!({ "message": "Not Found" }));
}

#[laravel::test]
async fn the_wrong_method_answers_json_and_keeps_the_allow_header(app: Application) {
    let response = app.post("/api/status").await;

    response
        .assert_status(405)
        .assert_header("content-type", "application/json")
        .assert_json(json!({ "message": "Method Not Allowed" }));
    assert!(response.header("allow").is_some_and(|allow| allow.contains("GET")));
}

#[laravel::test]
async fn bad_input_answers_json_even_when_the_client_asks_for_html(app: Application) {
    app.get("/api/status?lat=abc&lon=124.8")
        .header("accept", "text/html,application/xhtml+xml")
        .await
        .assert_bad_request()
        .assert_header("content-type", "application/json")
        .assert_json_path("errors.lat.0", "The lat field must be a number.");
}

#[laravel::test]
async fn the_health_check_is_left_alone(app: Application) {
    app.get("/up").await.assert_ok();
}
