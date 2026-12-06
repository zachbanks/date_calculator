//! Static assets, built into the binary. Pages link them with a content
//! version (`?v=<hash>`), so a deploy with new CSS or JS is picked up at
//! once while unchanged files stay cached.

use axum::http::header;
use axum::response::IntoResponse;
use std::sync::LazyLock;

const STYLE: &str = include_str!("../../assets/style.css");
const APP_JS: &str = include_str!("../../assets/app.js");
const WIDGETS_JS: &str = include_str!("../../assets/widgets.js");
const HTMX_JS: &str = include_str!("../../assets/htmx.min.js");

/// One hash over every asset: 12 hex digits of 64-bit FNV-1a.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in [STYLE, APP_JS, WIDGETS_JS, HTMX_JS]
        .iter()
        .flat_map(|s| s.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:012x}", hash & 0xffff_ffff_ffff)
});

/// The versioned URL of an asset, e.g. `/assets/app.js?v=1a2b3c4d5e6f`.
pub fn url(name: &str) -> String {
    format!("/assets/{name}?v={}", *VERSION)
}

pub async fn style() -> impl IntoResponse {
    asset("text/css", STYLE)
}

pub async fn app_js() -> impl IntoResponse {
    asset("text/javascript", APP_JS)
}

pub async fn widgets_js() -> impl IntoResponse {
    asset("text/javascript", WIDGETS_JS)
}

pub async fn htmx() -> impl IntoResponse {
    asset("text/javascript", HTMX_JS)
}

fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        body,
    )
}
