use std::io;
use std::sync::{Arc, Mutex};

use laravel::testing::prelude::*;
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Logs {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl io::Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);

        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Logs {
    type Writer = Logs;

    fn make_writer(&self) -> Logs {
        self.clone()
    }
}

fn capture() -> (Logs, tracing::subscriber::DefaultGuard) {
    let logs = Logs::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_ansi(false)
        .finish();

    (logs, tracing::subscriber::set_default(subscriber))
}

#[laravel::test]
async fn a_rejected_request_is_logged_with_its_reason_and_without_the_query(app: Application) {
    let (logs, _guard) = capture();

    app.get("/api/status?lat=abc&lon=124.8").await.assert_bad_request();

    let text = logs.text();
    assert!(text.contains("request rejected"), "{text}");
    assert!(text.contains("status=400"), "{text}");
    assert!(text.contains("method=GET"), "{text}");
    assert!(text.contains(r#"path="/api/status""#), "{text}");
    assert!(text.contains("The lat field must be a number."), "{text}");
    assert!(!text.contains("124.8"), "{text}");
    assert!(!text.contains("lat=abc"), "{text}");
}

#[laravel::test]
async fn an_unknown_path_is_logged_too(app: Application) {
    let (logs, _guard) = capture();

    app.get("/wp-login.php").await.assert_not_found();

    let text = logs.text();
    assert!(text.contains("request rejected"), "{text}");
    assert!(text.contains("status=404"), "{text}");
    assert!(text.contains(r#"path="/wp-login.php""#), "{text}");
}

#[laravel::test]
async fn a_successful_request_is_not_logged_as_rejected(app: Application) {
    let (logs, _guard) = capture();

    app.get("/up").await.assert_ok();

    assert!(!logs.text().contains("request rejected"), "{}", logs.text());
}
