//! Countdown cards, the quick-add form and its preview.

use super::layout::{breakdown, error_line, offset_text, status_chip, title_case, when};
use crate::app::QuickAddPreview;
use crate::view::EntryView;
use maud::{Markup, html};

/// One card: title, the big number, breakdown, date, alert chips, color.
pub fn card(entry: &EntryView) -> Markup {
    let tint = entry.color.as_ref().map(|c| format!("--tint: {c}"));
    let countdown = &entry.countdown;
    html! {
        a.card.past[countdown.past] href={ "/entries/" (entry.id) } style=[tint]
            data-id=(entry.id) draggable="false" {
            div.card-top {
                span.title { (entry.title) }
                span.grip aria-hidden="true" title="Drag to Reorder" { "⠿" }
            }
            div.count {
                span.num { (countdown.value) }
                @if !countdown.unit.is_empty() { span.unit { (title_case(&countdown.unit)) } }
            }
            (breakdown(countdown))
            div.when {
                (when(&entry.target))
                @if let Some(text) = &entry.repeat_text { span.repeat title="Repeats" { "↻ " (text) } }
            }
            @if !entry.alerts.is_empty() {
                div.chips {
                    span.section-label { "Reminders" }
                    @for alert in &entry.alerts { (status_chip(alert)) }
                }
            }
        }
    }
}

/// A grid of cards. `sortable` lets them be dragged into a new order.
pub fn cards(entries: &[EntryView], sortable: bool) -> Markup {
    html! {
        div.cards data-sortable[sortable] { @for entry in entries { (card(entry)) } }
    }
}

/// Ungrouped cards first, then one bordered section per group, A to Z.
/// Each keeps the order of `entries`.
pub fn grouped_cards(entries: &[EntryView], sortable: bool) -> Markup {
    let mut groups: Vec<(&str, Vec<EntryView>)> = Vec::new();
    let mut loose = Vec::new();
    for entry in entries {
        let Some(name) = entry.group.as_deref() else {
            loose.push(entry.clone());
            continue;
        };
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, members)) => members.push(entry.clone()),
            None => groups.push((name, vec![entry.clone()])),
        }
    }
    groups.sort_by_key(|(name, _)| name.to_lowercase());
    html! {
        @if !loose.is_empty() { (cards(&loose, sortable)) }
        @for (name, members) in &groups {
            section.group {
                h2.group-head { span.group-name { (name) } span.total { (members.len()) } }
                (cards(members, sortable))
            }
        }
    }
}

/// The quick-add form, with the live preview and a short guide.
pub fn quick_add(line: &str, error: Option<&str>) -> Markup {
    html! {
        form.quick method="post" action="/entries" {
            input #quick-add type="text" name="line" value=(line)
                placeholder="Dentist 3/14 9am"
                hx-get="/preview" hx-trigger="input changed delay:400ms"
                hx-target="#preview" autocomplete="off" spellcheck="false"
                enterkeyhint="done" aria-label="New Countdown" aria-describedby="preview";
            button type="submit" { "Add" }
        }
        div #preview .preview aria-live="polite" { (error_line(error)) }
    }
}

/// How to write a quick-add line.
pub fn guide() -> Markup {
    let rows: [(&str, &str); 9] = [
        ("Lease end 12/1", "Name, Then Date"),
        ("Call mom tom 6p", "Tomorrow at 6 PM"),
        ("Standup 0900", "Today at 09:00"),
        ("Launch fri 9pm PST", "With a Time Zone"),
        ("Renewal 1/5/27 @30d,7d", "Extra Alerts"),
        ("Taxes 4/15 @!0", "No Alert When Due"),
        ("Gym +90d #renewal", "Use a Template"),
        ("Rent 1/1 *1mo", "Repeat Every Month"),
        ("Oil change 8/1 /Car", "Put in a Group"),
    ];
    html! {
        details.guide open {
            summary { "Quick Add Guide" }
            dl {
                @for (example, meaning) in rows { dt { code { (example) } } dd { (meaning) } }
            }
            p.help { "You get an alert on the day by default." }
        }
    }
}

/// The live preview of a quick-add line.
pub fn preview(p: &QuickAddPreview) -> Markup {
    html! {
        div.ok {
            strong { (p.title) } span.sep { "→" } (when(&p.target))
            span.sep { "·" } (title_case(&p.countdown.text()))
            @if let Some(group) = &p.group { span.sep { "·" } span.group-name { (group) } }
            @if let Some(template) = &p.template { span.sep { "·" } "#" (template.to_lowercase()) }
            @if !p.offsets.is_empty() {
                span.sep { "·" } "Alerts "
                (p.offsets.iter().map(|o| offset_text(o)).collect::<Vec<_>>().join(", "))
            }
        }
    }
}

/// Shown while the line has no date yet.
pub fn preview_hint() -> Markup {
    html! {
        div.hint {
            "Add a date after the name, like " code { "12/25" } ", " code { "next fri" }
            " or " code { "+30d" } ". Press Enter to save."
        }
    }
}
