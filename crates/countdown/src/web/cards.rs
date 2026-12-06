//! Countdown cards and the lists made of them.

use super::layout::{error_line, page};
use crate::app::QuickAddPreview;
use crate::view::EntryView;
use maud::{Markup, html};

/// One card: big number, breakdown, title, date, alert chips, color.
pub fn card(e: &EntryView) -> Markup {
    let tint = e.color.as_ref().map(|c| format!("--tint: {c}"));
    html! {
        a.card.past[e.countdown.past] href={ "/entries/" (e.id) } style=[tint] {
            div {
                span.num { (e.countdown.value) }
                @if !e.countdown.unit.is_empty() { span.unit { (e.countdown.unit) } }
            }
            @if e.countdown.breakdown != e.countdown.text() {
                div.breakdown { (e.countdown.breakdown) }
            }
            div.title { (e.title) }
            div.when {
                (e.target.when)
                @if let Some(original) = &e.target.when_original { " (" (original) ")" }
            }
            (chips(e))
        }
    }
}

/// The alert chips; sent ones are greyed out.
fn chips(e: &EntryView) -> Markup {
    html! {
        @if !e.alerts.is_empty() {
            div.chips {
                @for a in &e.alerts {
                    span class={ "chip " (a.status.as_str()) }
                        title={ (a.label) " · " (a.channel.display_name()) " · " (a.fire_at_home) } {
                        (a.offset)
                    }
                }
            }
        }
    }
}

pub fn cards(entries: &[EntryView]) -> Markup {
    html! {
        div.cards { @for e in entries { (card(e)) } }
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
        strong { (p.title) } " — " (p.target.when)
        @if let Some(original) = &p.target.when_original { " (" (original) ")" }
        " · " (p.countdown.text())
        @if let Some(t) = &p.template { " · #" (t.to_lowercase()) }
        @if !p.offsets.is_empty() { " · alerts " (p.offsets.join(", ")) }
    }
}

/// Trash (kept 30 days) and the archive.
pub fn trash(trashed: &[EntryView], archived: &[EntryView]) -> Markup {
    page(
        "Trash",
        "/trash",
        html! {
            h1 { "Trash" }
            p.help { "Deleted entries are kept for 30 days. Open one to restore it." }
            @if trashed.is_empty() { p.help { "Trash is empty." } }
            (cards(trashed))
            @if !archived.is_empty() {
                h2 { "Archived" }
                (cards(archived))
            }
        },
    )
}

/// Countdowns: quick add, active cards soonest first, then Done.
pub fn countdowns(
    active: &[EntryView],
    done: &[EntryView],
    line: &str,
    error: Option<&str>,
) -> Markup {
    page(
        "Countdowns",
        "/",
        html! {
            (quick_add(line, error))
            @if active.is_empty() { p.help { "Nothing counting down yet. Add a date above." } }
            (cards(active))
            @if !done.is_empty() {
                h2 { "Done" }
                (cards(done))
            }
        },
    )
}
