//! Optional HOI4 graphics imported locally from a user's installed copy.
//! Only preview images under data/hoi4/ui are loaded; no proprietary images
//! are committed with this independent Rust project.
use vulkan::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

thread_local! {
    static PREVIEWS: RefCell<HashMap<String,(Option<Texture2D>,u64)>> =
        RefCell::new(HashMap::new());
    static ACCESS: Cell<u64> = const { Cell::new(0) };
}
fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn path(kind: &str, key: &str) -> Option<String> {
    if !matches!(
        kind,
        "research" | "equipment" | "portraits" | "flags" | "focus" | "army"
        | "construction" | "production"
    ) || !safe(key)
    {
        return None;
    }
    Some(format!("data/hoi4/ui/{kind}/{key}.png"))
}

fn push_alias(out: &mut Vec<String>, value: impl Into<String>) {
    let value = value.into();
    if safe(&value) && !out.iter().any(|v| v == &value) {
        out.push(value);
    }
}

fn aliases(kind: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    push_alias(&mut out, key);
    push_alias(&mut out, format!("{key}_medium"));
    push_alias(&mut out, format!("{key}_small"));

    // HOI4 tech/equipment IDs often differ from texture stems.
    // Examples: infantry_equipment_1 -> infantry1, artillery_equipment_1 -> artillery1,
    // improved_infantry_weapons -> infantry2 / infantry_weapons2.
    if kind == "focus" {
        if let Some(rest) = key.strip_prefix("focus_") {
            push_alias(&mut out, rest);
        } else {
            push_alias(&mut out, format!("focus_{key}"));
        }
    }
    if matches!(kind, "research" | "equipment") {
        if let Some(base) = key.strip_suffix("_equipment") {
            push_alias(&mut out, base);
            push_alias(&mut out, format!("{base}1"));
        }
        if let Some((base, n)) = key.rsplit_once('_') {
            if n.chars().all(|c| c.is_ascii_digit()) {
                push_alias(&mut out, format!("{base}{n}"));
                if let Some(prefix) = base.strip_suffix("_equipment") {
                    push_alias(&mut out, format!("{prefix}{n}"));
                }
                if let Some(prefix) = base.strip_suffix("_weapons") {
                    push_alias(&mut out, format!("{prefix}{n}"));
                }
            }
        }
        if key == "improved_infantry_weapons" {
            push_alias(&mut out, "infantry2");
            push_alias(&mut out, "infantry_weapons2");
        }
        if key == "advanced_infantry_weapons" {
            push_alias(&mut out, "infantry3");
            push_alias(&mut out, "infantry_weapons3");
        }
        if key == "basic_machine_tools" {
            push_alias(&mut out, "basic_machine_tools_medium");
        }
        if key.contains("infantry_equipment") {
            push_alias(&mut out, "archetype_infantry_equipment");
        }
        if key.contains("artillery_equipment") {
            push_alias(&mut out, "archetype_artillery_equipment");
            push_alias(&mut out, "artillery_equipment");
            push_alias(&mut out, "artillery1");
        }
        if key.contains("support_equipment") {
            push_alias(&mut out, "support_equipment_1");
        }
        if key.contains("motorized") {
            push_alias(&mut out, "archetype_motorized_equipment");
            push_alias(&mut out, "motorized_equipment_1");
        }
        if key.contains("light_tank") {
            push_alias(&mut out, "archetype_light_tank_equipment");
            push_alias(&mut out, "basic_light_tank_chassis");
        }
        if key.contains("medium_tank") {
            push_alias(&mut out, "archetype_medium_tank_equipment");
            push_alias(&mut out, "basic_medium_tank_chassis");
        }
        if key.contains("heavy_tank") {
            push_alias(&mut out, "archetype_heavy_tank_equipment");
        }
    }
    out
}
fn get(kind: &str, key: &str) -> Option<Texture2D> {
    let file = path(kind, key)?;
    let tick = ACCESS.with(|access| {
        let value = access.get().wrapping_add(1);
        access.set(value);
        value
    });
    PREVIEWS.with(|cell| {
        let mut previews = cell.borrow_mut();
        if let Some((texture, access)) = previews.get_mut(&file) {
            *access = tick;
            return texture.clone();
        }
        // Bound GPU memory on older mobile devices. Evict least-recently-used
        // icons instead of permanently disabling graphics after 320 lookups.
        if previews.len() >= 320 {
            if let Some(oldest) = previews
                .iter()
                .min_by_key(|(_, (_, last))| *last)
                .map(|(name, _)| name.clone())
            {
                previews.remove(&oldest);
            }
        }
        let texture = image::open(&file).ok().and_then(|image| {
            let rgba = image.to_rgba8();
            if rgba.width() == 0 || rgba.height() == 0 || rgba.width() > 256 || rgba.height() > 256
            {
                return None;
            }
            let t = Texture2D::from_rgba8(rgba.width() as u16, rgba.height() as u16, rgba.as_raw());
            t.set_filter(FilterMode::Linear);
            Some(t)
        });
        previews.insert(file, (texture.clone(), tick));
        texture
    })
}
/// RGBA preview for the open-source egui HUD. Returns the first alias found.
pub fn rgba(kind: &str, key: &str) -> Option<(u32, u32, Vec<u8>)> {
    for candidate in aliases(kind, key) {
        let Some(file) = path(kind, &candidate) else {
            continue;
        };
        if let Ok(image) = image::open(&file) {
            let rgba = image.to_rgba8();
            if rgba.width() > 0 && rgba.height() <= 256 && rgba.width() <= 256 {
                return Some((rgba.width(), rgba.height(), rgba.into_raw()));
            }
        }
    }
    None
}

/// Cache egui texture handles so imported icons upload once per session.
pub fn egui_texture(ctx: &vulkan::egui::Context, kind: &str, key: &str) -> Option<vulkan::egui::TextureId> {
    use std::collections::HashMap;
    thread_local! {
        static EGUI: RefCell<HashMap<String, Option<vulkan::egui::TextureId>>> =
            RefCell::new(HashMap::new());
    }
    let cache_key = format!("{kind}/{key}");
    EGUI.with(|cell| {
        let mut map = cell.borrow_mut();
        if let Some(id) = map.get(&cache_key) {
            return *id;
        }
        let id = rgba(kind, key).map(|(w, h, bytes)| {
            vulkan::ui::load_rgba(ctx, &cache_key, w, h, &bytes)
        });
        map.insert(cache_key, id);
        id
    })
}

pub fn draw(kind: &str, key: &str, r: Rect) -> bool {
    if r.w <= 1. || r.h <= 1. {
        return false;
    }
    for candidate in aliases(kind, key) {
        let Some(texture) = get(kind, &candidate) else {
            continue;
        };
        let scale = (r.w / texture.width()).min(r.h / texture.height());
        let w = texture.width() * scale;
        let h = texture.height() * scale;
        draw_texture_ex(
            &texture,
            r.x + (r.w - w) * 0.5,
            r.y + (r.h - h) * 0.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(w, h)),
                ..Default::default()
            },
        );
        return true;
    }
    false
}
/// Candidate aliases cover GFX_name, GFX_name_medium and GFX_name_small.
pub fn draw_equipment(key: &str, r: Rect) -> bool {
    draw("equipment", key, r)
}
pub fn draw_technology(key: &str, r: Rect) -> bool {
    draw("research", key, r)
}
pub fn portrait(character_id: &str, r: Rect) -> bool {
    draw("portraits", character_id, r)
}
pub fn country_portrait(tag: &str, r: Rect) -> bool {
    draw("portraits", &format!("country_{tag}"), r)
}
/// Command-bar icon imported from the installed HOI4 interface.
pub fn command_icon(key: &str, r: Rect) -> bool {
    draw("army", key, r)
}
pub fn construction_icon(key: &str, r: Rect) -> bool {
    draw("construction", key, r)
}
pub fn production_icon(key: &str, r: Rect) -> bool {
    draw("production", key, r)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_image_keys_are_sandboxed() {
        assert!(path("research", "basic_machine_tools").is_some());
        assert!(path("portraits", "GER_erwin_rommel").is_some());
        assert!(path("research", "../../etc/passwd").is_none());
        assert!(path("gfx", "something").is_none());
    }
    #[test]
    fn focus_icon_keys_resolve_to_imported_files() {
        assert!(aliases("focus", "ARG_air_force").contains(&"focus_ARG_air_force".to_string()));
        assert!(aliases("focus", "focus_ARG_air_force")
            .contains(&"focus_ARG_air_force".to_string()));
    }
}
