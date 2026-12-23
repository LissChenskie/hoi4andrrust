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
    static PAINT: RefCell<Option<(Vec<ClippedPrimitive>, TexturesDelta)>> =
        const { RefCell::new(None) };
    static PIXELS_PER_POINT: Cell<f32> = const { Cell::new(1.0) };
}

pub fn context() -> Context {
    CONTEXT.with(|ctx| ctx.clone())
}

/// Initialize the winit bridge once the native window exists.
pub(crate) fn attach(window: &Window) {
    let ctx = context();
    let scale = window.scale_factor() as f32;
    PIXELS_PER_POINT.set(scale.max(0.25));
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
    PAINT.with(|slot| *slot.borrow_mut() = None);
}

pub(crate) fn on_window_event(window: &Window, event: &WindowEvent) {
    STATE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            let _ = state.on_window_event(window, event);
        }
    });
}

/// True when egui owns the pointer/keyboard (e.g. hovering a panel or typing).
/// Legacy map/input handlers must ignore events in that case.
pub fn wants_pointer() -> bool {
    CONTEXT.with(|ctx| ctx.wants_pointer_input() || ctx.is_pointer_over_area())
}

pub fn wants_keyboard() -> bool {
    CONTEXT.with(|ctx| ctx.wants_keyboard_input())
}

/// Run one egui pass, collecting paint commands for `render::present()`.
/// The closure returns whatever it wants; callers read state from the context.
pub fn draw<F: FnOnce(&Context) -> T, T>(f: F) -> T {
    let ctx = context();
    let input = STATE.with(|slot| {
        let current = crate::window::window();
        slot.borrow_mut()
            .as_mut()
            .zip(current.as_ref())
            .map(|(state, window)| state.take_egui_input(window))
    });
    let input = match input {
        Some(input) => input,
        None => egui::RawInput::default(),
    };
    let mut result: Option<T> = None;
    let full = ctx.run(input, |ctx| {
        let value = f(ctx);
        result = Some(value);
    });
    let primitives = ctx.tessellate(full.shapes, full.pixels_per_point);
    PAINT.with(|slot| *slot.borrow_mut() = Some((primitives, full.textures_delta)));
    result.expect("egui closure result")
}

pub(crate) fn take_paint() -> (Vec<ClippedPrimitive>, TexturesDelta) {
    PAINT.with(|slot| {
        slot.borrow_mut()
            .take()
            .unwrap_or_else(|| (Vec::new(), TexturesDelta::default()))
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
