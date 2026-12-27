//! Integration of the open-source `egui` immediate-mode GUI with the Vulkan
//! (wgpu) frame loop. Winit events are forwarded to `egui-winit`, the game
//! builds its HOI4-style interface on the `egui::Context` before `next_frame()`,
//! and `render::present()` paints the resulting meshes over the map.

use std::cell::{Cell, RefCell};

pub use egui;
pub use egui::{Color32, Context, FontId, RichText, TextureId, ViewportId};

use egui::{ClippedPrimitive, TexturesDelta};
use egui_wgpu::ScreenDescriptor;
use winit::event::WindowEvent;
use winit::window::Window;

thread_local! {
    static CONTEXT: Context = Context::default();
    static STATE: RefCell<Option<egui_winit::State>> = const { RefCell::new(None) };
    static PAINT: RefCell<(Vec<ClippedPrimitive>, TexturesDelta)> =
        RefCell::new((Vec::new(), TexturesDelta::default()));
    static FRAME_INPUT: RefCell<Option<egui::RawInput>> = const { RefCell::new(None) };
    static TOUCH_POINTS: RefCell<Vec<(u64, egui::Pos2)>> = const { RefCell::new(Vec::new()) };
    static PIXELS_PER_POINT: Cell<f32> = const { Cell::new(1.0) };
}

pub fn context() -> Context {
    CONTEXT.with(|ctx| ctx.clone())
}

/// Reset per-frame egui input and paint accumulation before a new game frame.
/// Multiple `draw` calls may register independent HUD layers in the same frame;
/// only the first receives the frame's winit events, and all shapes are painted.
pub(crate) fn begin_frame() {
    FRAME_INPUT.with(|slot| *slot.borrow_mut() = None);
    PAINT.with(|slot| {
        let mut paint = slot.borrow_mut();
        paint.0.clear();
        paint.1 = TexturesDelta::default();
    });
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

/// Run one egui layer. Multiple layers per frame share the frame's winit
/// events (delivered to the first call) and accumulate paint for `present()`.
/// The closure returns whatever it wants; callers read state from the context.
pub fn draw<F: FnOnce(&Context) -> T, T>(f: F) -> T {
    let ctx = context();
    let input = FRAME_INPUT.with(|slot| {
        let mut frame = slot.borrow_mut();
        if let Some(cached) = frame.as_mut() {
            let mut repeated = cached.clone();
            repeated.events.clear();
            repeated
        } else {
            let input = STATE.with(|slot| {
                let current = crate::window::window();
                slot.borrow_mut()
                    .as_mut()
                    .zip(current.as_ref())
                    .map(|(state, window)| state.take_egui_input(window))
            });
            let input = input.unwrap_or_default();
            *frame = Some(input.clone());
            input
        }
    });
    let mut result: Option<T> = None;
    let full = ctx.run(input, |ctx| {
        let value = f(ctx);
        result = Some(value);
    });
    let primitives = ctx.tessellate(full.shapes, full.pixels_per_point);
    PAINT.with(|slot| {
        let mut paint = slot.borrow_mut();
        paint.0.extend(primitives);
        paint.1.append(full.textures_delta);
    });
    result.expect("egui closure result")
}

pub(crate) fn take_paint() -> (Vec<ClippedPrimitive>, TexturesDelta) {
    PAINT.with(|slot| {
        let mut paint = slot.borrow_mut();
        (
            std::mem::take(&mut paint.0),
            std::mem::replace(&mut paint.1, TexturesDelta::default()),
        )
    })
}

pub(crate) fn screen_descriptor(width: u32, height: u32) -> ScreenDescriptor {
    ScreenDescriptor {
        size_in_pixels: [width.max(1), height.max(1)],
        pixels_per_point: PIXELS_PER_POINT.get(),
    }
}

/// Load an RGBA8 image into egui's texture cache.
pub fn load_rgba(ctx: &Context, name: &str, width: u32, height: u32, rgba: &[u8]) -> TextureId {
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba,
    );
    ctx.load_texture(
        name,
        color_image,
        egui::TextureOptions::LINEAR,
    )
    .id()
}
