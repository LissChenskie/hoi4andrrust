//! Integration of the open-source `egui` immediate-mode GUI with the Vulkan
//! (wgpu) frame loop. Winit events are forwarded to `egui-winit`, the game
//! builds its HOI4-style interface on the `egui::Context` before `next_frame()`,
//! and `render::present()` paints the resulting meshes over the map.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub use egui;
pub use egui::{Color32, Context, FontId, RichText, TextureId, ViewportId};

use egui::{ClippedPrimitive, TexturesDelta};
use egui_wgpu::ScreenDescriptor;
use winit::event::WindowEvent;
use winit::window::Window;

thread_local! {
    static CONTEXT: Context = Context::default();
    static STATE: RefCell<Option<egui_winit::State>> = const { RefCell::new(None) };
    static FRAME_INPUT: RefCell<Option<egui::RawInput>> = const { RefCell::new(None) };
    static FRAME_BEGUN: RefCell<bool> = const { RefCell::new(false) };
    static TOUCH_POINTS: RefCell<Vec<(u64, egui::Pos2)>> = const { RefCell::new(Vec::new()) };
    static PIXELS_PER_POINT: Cell<f32> = const { Cell::new(1.0) };
    static TEXTURE_HANDLES: RefCell<HashMap<String, egui::TextureHandle>> =
        RefCell::new(HashMap::new());
}

pub fn context() -> Context {
    CONTEXT.with(|ctx| ctx.clone())
}

/// Reset per-frame egui input state before a new game frame.
/// All `ui::draw` layers within one frame share a single egui frame.
pub(crate) fn begin_frame() {
    FRAME_INPUT.with(|slot| *slot.borrow_mut() = None);
    FRAME_BEGUN.with(|slot| *slot.borrow_mut() = false);
}

/// Initialize the winit bridge once the native window exists.
pub(crate) fn attach(window: &Window) {
    let ctx = context();
    let scale = window.scale_factor() as f32;
    PIXELS_PER_POINT.set(scale.max(0.25));
    // Use the local condensed UI font (with Cyrillic) when available; otherwise
    // keep egui's bundled default fonts so text is always tessellated.
    if let Ok(bytes) = std::fs::read("data/hoi4/gfx/fonts/RobotoCondensed-Regular.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("ui-condensed".into(), egui::FontData::from_owned(bytes));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "ui-condensed".into());
        ctx.set_fonts(fonts);
    }
    let state = egui_winit::State::new(
        ctx,
        ViewportId::ROOT,
        window,
        Some(scale),
        None,
    );
    STATE.with(|slot| *slot.borrow_mut() = Some(state));
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn detach() {
    STATE.with(|slot| *slot.borrow_mut() = None);
    FRAME_INPUT.with(|slot| *slot.borrow_mut() = None);
    begin_frame();
}

pub(crate) fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::Touch(touch) = event {
        let scale = PIXELS_PER_POINT.get();
        let pos = egui::pos2(
            touch.location.x as f32 / scale,
            touch.location.y as f32 / scale,
        );
        TOUCH_POINTS.with(|slot| {
            let mut points = slot.borrow_mut();
            points.retain(|(id, _)| *id != touch.id);
            if !matches!(touch.phase, winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled)
            {
                points.push((touch.id, pos));
            }
        });
    }
    STATE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            let _ = state.on_window_event(window, event);
        }
    });
}

/// Active touch points in logical (egui) coordinates, shared by all HUD layers.
pub fn touch_points() -> Vec<(u64, egui::Pos2)> {
    TOUCH_POINTS.with(|slot| slot.borrow().clone())
}

/// True when egui owns the pointer/keyboard (e.g. hovering a panel or typing).
/// Legacy map/input handlers must ignore events in that case.
pub fn wants_pointer() -> bool {
    CONTEXT.with(|ctx| ctx.wants_pointer_input() || ctx.is_pointer_over_area())
}

pub fn wants_keyboard() -> bool {
    CONTEXT.with(|ctx| ctx.wants_keyboard_input())
}

/// Pull this frame's winit input on the first `draw` call.
fn ensure_frame_input() {
    if FRAME_INPUT.with(|slot| slot.borrow().is_some()) {
        return;
    }
    let input = STATE.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .zip(crate::window::window().as_ref())
            .map(|(state, window)| state.take_egui_input(window))
    });
    let input = input.unwrap_or_default();
    FRAME_INPUT.with(|slot| {
        *slot.borrow_mut() = Some(input);
    });
}

/// Start the egui frame exactly once per game frame: all HUD layers drawn
/// within one frame share the same `InputState`, so clicks are seen by every
/// layer exactly once (press + release in the same frame).
fn frame_begun() -> bool {
    FRAME_BEGUN.with(|slot| *slot.borrow())
}

fn set_frame_begun(v: bool) {
    FRAME_BEGUN.with(|slot| *slot.borrow_mut() = v);
}

fn ensure_frame_begun() {
    if frame_begun() {
        return;
    }
    let input = FRAME_INPUT.with(|slot| slot.borrow_mut().take());
    let ctx = context();
    if let Some(input) = input {
        ctx.begin_frame(input);
    }
    set_frame_begun(true);
}

/// Run one egui layer. Multiple layers per frame share the frame's winit
/// events and are registered on the same egui frame; callers read state
/// from the context.
pub fn draw<F: FnOnce(&Context) -> T, T>(f: F) -> T {
    ensure_frame_input();
    ensure_frame_begun();
    f(&context())
}

pub(crate) fn take_paint() -> (Vec<ClippedPrimitive>, TexturesDelta) {
    if !frame_begun() {
        return (Vec::new(), TexturesDelta::default());
    }
    let ctx = context();
    let full = ctx.end_frame();
    let primitives = ctx.tessellate(full.shapes, full.pixels_per_point);
    set_frame_begun(false);
    (primitives, full.textures_delta)
}

pub(crate) fn screen_descriptor(width: u32, height: u32) -> ScreenDescriptor {
    ScreenDescriptor {
        size_in_pixels: [width.max(1), height.max(1)],
        pixels_per_point: PIXELS_PER_POINT.get(),
    }
}

/// Load an RGBA8 image into egui's texture cache.
///
/// egui releases a `TextureId` as soon as its `TextureHandle` is dropped, so
/// handles must outlive the frame that uploaded them. Keep them alive for the
/// session; callers reuse the returned id for every later frame.
pub fn load_rgba(ctx: &Context, name: &str, width: u32, height: u32, rgba: &[u8]) -> TextureId {
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba,
    );
    let handle = ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR);
    let id = handle.id();
    TEXTURE_HANDLES.with(|slot| {
        slot.borrow_mut().insert(name.to_owned(), handle);
    });
    id
}
