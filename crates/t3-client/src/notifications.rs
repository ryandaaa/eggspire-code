use tracing::debug;

/// Send a native OS desktop notification when an agent finishes or requests approval.
/// Silently no-ops in headless environments (e.g. VPS or CI without a notification daemon).
pub fn notify_desktop(summary: &str, body: &str) {
    let summary = summary.to_string();
    let body = body.to_string();
    std::thread::spawn(move || {
        let res = notify_rust::Notification::new()
            .appname("Eggspire Code")
            .summary(&summary)
            .body(&body)
            .show();
        if let Err(err) = res {
            debug!("desktop notification skipped: {err}");
        }
    });
}
