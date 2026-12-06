//! Countdown cards, the quick-add form and its preview.

use super::layout::{breakdown, error_line, status_chip, when};
use crate::app::QuickAddPreview;
use crate::view::EntryView;
use maud::{Markup, html};

/// One card: big number, breakdown, title, date, alert chips, color.
pub fn card(entry: &EntryView) -> Markup {
    let tint = entry.color.as_ref().map(|c| format!("--tint: {c}"));
    let countdown = &entry.countdown;
    html! {
        a.card.past[countdown.past] href={ "/entries/" (entry.id) } style=[tint] {
            div {
                span.num { (countdown.value) }
                @if !countdown.unit.is_empty() { span.unit { (countdown.unit) } }
            }
            (breakdown(countdown))
            div.title { (entry.title) }
            div.when { (when(&entry.target)) }
            @if !entry.alerts.is_empty() {
                div.chips { @for alert in &entry.alerts { (status_chip(alert)) } }
            }
        }
    }
}

/// A grid of cards.
pub fn cards(entries: &[EntryView]) -> Markup {
    html! {
        div.cards { @for entry in entries { (card(entry)) } }
    }
}

/// The quick-add form, with the live preview under it.
pub fn quick_add(line: &str, error: Option<&str>) -> Markup {
    html! {
        form.quick method="post" action="/entries" {
            input type="text" name="line" value=(line) autofocus
                placeholder="Dentist recall 11/24/2026+90d @30d,7d #renewal"
                hx-get="/preview" hx-trigger="input changed delay:250ms"
                hx-target="#preview" autocomplete="off" aria-label="Quick add";
            button type="submit" { "Add" }
        }
        div #preview .preview aria-live="polite" { (error_line(error)) }
    }
}

/// The live preview of a quick-add line.
pub fn preview(p: &QuickAddPreview) -> Markup {
    html! {
        strong { (p.title) } " — " (when(&p.target))
        " · " (p.countdown.text())
        @if let Some(template) = &p.template { " · #" (template.to_lowercase()) }
        @if !p.offsets.is_empty() { " · alerts " (p.offsets.join(", ")) }
    }
}
