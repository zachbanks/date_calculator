//! Static assets, built into the binary. Pages link them with a content
//! version (`?v=<hash>`), so a deploy with new CSS or JS is picked up at
//! once while unchanged files stay cached.

use axum::http::header;
use axum::response::IntoResponse;
use std::sync::LazyLock;

const STYLE: &str = include_str!("../../assets/style.css");
/// Built from `web/src` (TypeScript) by `npm run build`; never edited by hand.
const APP_JS: &str = include_str!("../../assets/app.js");
const HTMX_JS: &str = include_str!("../../assets/htmx.min.js");
/// The app icon (README, large sizes).
const ICON_SVG: &str = include_str!("../../assets/icon.svg");
/// The icon simplified for browser tabs (16–32 px).
const FAVICON_SVG: &str = include_str!("../../assets/favicon.svg");
/// `icon.svg` rendered at 180 px with square corners (iOS rounds them).
const TOUCH_ICON: &[u8] = include_bytes!("../../assets/apple-touch-icon.png");
/// Inter, variable weight (SIL Open Font License; see `assets/fonts`).
const INTER: &[u8] = include_bytes!("../../assets/fonts/InterVariable.woff2");

/// One hash over every asset: 12 hex digits of 64-bit FNV-1a.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let texts = [STYLE, APP_JS, HTMX_JS, ICON_SVG, FAVICON_SVG];
    let bytes = texts
        .iter()
        .flat_map(|s| s.bytes())
        .chain(TOUCH_ICON.iter().copied());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:012x}", hash & 0xffff_ffff_ffff)
});

/// The versioned URL of an asset, e.g. `/assets/app.js?v=1a2b3c4d5e6f`.
pub fn url(name: &str) -> String {
    format!("/assets/{name}?v={}", *VERSION)
}

/// `GET /assets/style.css`.
pub async fn style() -> impl IntoResponse {
    asset("text/css", STYLE.as_bytes())
}

/// `GET /assets/app.js`.
pub async fn app_js() -> impl IntoResponse {
    asset("text/javascript", APP_JS.as_bytes())
}

/// `GET /assets/htmx.min.js`.
pub async fn htmx() -> impl IntoResponse {
    asset("text/javascript", HTMX_JS.as_bytes())
}

/// `GET /assets/icon.svg`.
pub async fn icon() -> impl IntoResponse {
    asset("image/svg+xml", ICON_SVG.as_bytes())
}

/// `GET /assets/favicon.svg`.
pub async fn favicon() -> impl IntoResponse {
    asset("image/svg+xml", FAVICON_SVG.as_bytes())
}

/// `GET /assets/apple-touch-icon.png`.
pub async fn touch_icon() -> impl IntoResponse {
    asset("image/png", TOUCH_ICON)
}

/// `GET /assets/InterVariable.woff2`. Its URL is fixed (style.css names
/// it), so it is cached for a day, not forever.
pub async fn inter() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        INTER,
    )
}

fn asset(content_type: &'static str, body: &'static [u8]) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        body,
    )
}
