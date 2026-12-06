//! What the HTTP senders share: the client and the mapping from an
//! HTTP result to a [`SendOutcome`]. Error text names the service and
//! the status, never a token.

use super::SendOutcome;
use std::time::Duration;

/// How long one delivery attempt may take.
const TIMEOUT: Duration = Duration::from_secs(15);

/// Longest service error text kept in an alert's last error.
const MAX_DETAIL: usize = 200;

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .expect("HTTP client")
}

/// Sent on 2xx. Network errors, 429 and 5xx are worth retrying; other
/// statuses (bad token, bad request, unknown service) are not.
pub async fn outcome(
    service: &str,
    result: Result<reqwest::Response, reqwest::Error>,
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
    let detail = response.text().await.unwrap_or_default();
    let detail: String = detail.trim().chars().take(MAX_DETAIL).collect();
    let error = if detail.is_empty() {
        format!("{service} returned {status}")
    } else {
        format!("{service} returned {status}: {detail}")
    };
    if status.as_u16() == 429 || status.is_server_error() {
        SendOutcome::Retryable(error)
    } else {
        SendOutcome::Permanent(error)
    }
}
