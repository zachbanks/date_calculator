//! What the HTTP senders share: the client, endpoint URLs and the
//! mapping from an HTTP result to a [`SendOutcome`]. Error text names
//! the service and the status, never a secret.

use super::SendOutcome;
use serde_json::Value;
use std::time::Duration;

/// How long one delivery attempt may take.
const TIMEOUT: Duration = Duration::from_secs(15);

/// Longest service error text kept in an alert's last error.
const MAX_DETAIL: usize = 200;

/// The HTTP client for one sender, with the attempt timeout.
///
/// # Panics
///
/// If the TLS backend can't start, which is a broken build, not a
/// runtime condition.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .expect("HTTP client")
}

/// `path` under `base_url`, ignoring a trailing slash on the base.
pub fn endpoint(base_url: &str, path: &str) -> String {
    format!("{}{path}", base_url.trim_end_matches('/'))
}

/// Sent on 2xx. Network errors, 429 and 5xx are worth retrying; other
/// statuses (bad token, bad request, unknown service) are not.
/// `secrets` are masked in the error text, in case a proxy echoes the
/// request back.
pub async fn classify_response(
    service: &str,
    result: Result<reqwest::Response, reqwest::Error>,
    secrets: &[&str],
) -> SendOutcome {
    let response = match result {
        Ok(response) => response,
        Err(err) => {
            let reason = if err.is_timeout() {
                "timed out"
            } else {
                "unreachable"
            };
            return SendOutcome::Retryable(format!("{service} {reason}"));
        }
    };
    let status = response.status();
    if status.is_success() {
        return SendOutcome::Sent;
    }
    let body = response.text().await.unwrap_or_default();
    let mut error = match service_reason(&body) {
        Some(reason) => format!("{service} returned {status}: {reason}"),
        None => format!("{service} returned {status}"),
    };
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        error = error.replace(secret, "[redacted]");
    }
    if status.as_u16() == 429 || status.is_server_error() {
        SendOutcome::Retryable(error)
    } else {
        SendOutcome::Permanent(error)
    }
}

/// The service's own reason from a JSON error body: Pushover's
/// `errors` list or HA's `message`. Anything else (HTML, a proxy page)
/// is dropped.
fn service_reason(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body).ok()?;
    let reason = match (&json["errors"], &json["message"]) {
        (Value::Array(errors), _) => errors
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; "),
        (_, Value::String(message)) => message.clone(),
        _ => return None,
    };
    let reason: String = reason.trim().chars().take(MAX_DETAIL).collect();
    Some(reason).filter(|r| !r.is_empty())
}
