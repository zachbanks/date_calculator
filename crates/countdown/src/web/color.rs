//! The color field: a row of swatches, a "none" choice and a custom
//! color. Each choice is a radio button, so the field works without
//! scripts; app.js only copies the custom picker's color into its radio.

use maud::{Markup, html};

/// The swatches offered, in rainbow order.
const SWATCHES: [(&str, &str); 10] = [
    ("#ef4444", "Red"),
    ("#f97316", "Orange"),
    ("#e0a526", "Amber"),
    ("#22c55e", "Green"),
    ("#14b8a6", "Teal"),
    ("#3b82f6", "Blue"),
    ("#6366f1", "Indigo"),
    ("#a855f7", "Purple"),
    ("#ec4899", "Pink"),
    ("#64748b", "Slate"),
];

/// What the custom picker starts on when the color is a swatch or none.
const CUSTOM_START: &str = "#e0a526";

/// The `color` field. `value` is the saved hex color, or "" for none;
/// `none_label` names what none means here ("From Template").
pub fn color_field(value: &str, none_label: &str) -> Markup {
    let value = value.trim().to_lowercase();
    let custom = !value.is_empty() && !SWATCHES.iter().any(|(hex, _)| *hex == value);
    let custom_value = if custom { value.as_str() } else { CUSTOM_START };
    html! {
        fieldset.color-picker {
            legend { "Color" }
            label.swatch.none title=(none_label) {
                input type="radio" name="color" value="" checked[value.is_empty()];
                span.sr { (none_label) }
            }
            @for (hex, name) in SWATCHES {
                label.swatch style={ "--swatch: " (hex) } title=(name) {
                    input type="radio" name="color" value=(hex) checked[value == hex];
                    span.sr { (name) }
                }
            }
            label.swatch.custom.is-set[custom] title="Custom Color"
                style=[custom.then(|| format!("--swatch: {custom_value}"))] {
                input type="radio" name="color" value=(custom_value) checked[custom] data-custom-color;
                input type="color" value=(custom_value) aria-label="Custom Color";
            }
        }
    }
}
