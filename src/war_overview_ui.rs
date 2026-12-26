//! Battle/war status sheet using the actual campaign's belligerents.
//! Cumulative land/air/naval losses are not yet persisted by the simulation.
//! Display the available recent land losses without mislabeling them as totals.
use vulkan::prelude::*;

pub fn badge_bounds() -> Rect {
    let width = (screen_width() * 0.25).clamp(135.0, 210.0);
    Rect::new((screen_width() - width) * 0.5, 35.0, width, 31.0)
}
pub fn modal_bounds() -> Rect {
    let width = (screen_width() - 24.0).min(640.0).max(280.0);
    let height = (screen_height() - 40.0).min(520.0).max(300.0);
    Rect::new(
        (screen_width() - width) * 0.5,
        (screen_height() - height) * 0.5,
        width,
        height,
    )
}
