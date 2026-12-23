//! Window creation and the frame-driving executor.
//!
//! The game is written as `async fn main()` and uses `next_frame().await` to
//! yield. We drive that future from winit's `RedrawRequested` event: one poll
//! per redraw, presenting exactly once per displayed frame.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::Instant;

use winit::dpi::LogicalSize;
use winit::event::{Event, WindowEvent};
use winit::event_loop::EventLoop;
use winit::window::{Window, WindowBuilder};

use crate::input;
use crate::render::{self, Gfx};
use crate::ui;

/// Window configuration used by the Vulkan backend.
pub struct Conf {
    pub window_title: String,
    pub window_width: i32,
    pub window_height: i32,
    pub high_dpi: bool,
    pub fullscreen: bool,
    pub sample_count: i32,
    pub window_resizable: bool,
}

impl Default for Conf {
    fn default() -> Self {
        Self {
            window_title: "HOI4 Mobile".to_owned(),
            window_width: 1280,
            window_height: 720,
            high_dpi: true,
            fullscreen: false,
            sample_count: 1,
            window_resizable: true,
        }
    }
}

#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<AndroidApp> = std::sync::OnceLock::new();

thread_local! {
    static DPI: Cell<f32> = const { Cell::new(1.0) };
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    static LAST_FRAME: Cell<Instant> = Cell::new(Instant::now());
    static FRAME_TIME: Cell<f32> = const { Cell::new(0.0) };
    static WINDOW: RefCell<Option<Arc<Window>>> = const { RefCell::new(None) };
}

pub fn screen_width() -> f32 {
    render::screen_size().0
}

pub fn screen_height() -> f32 {
    render::screen_size().1
}

pub fn screen_dpi_scale() -> f32 {
    DPI.with(|dpi| dpi.get())
}

pub fn get_frame_time() -> f32 {
    FRAME_TIME.with(|time| time.get())
}

pub fn get_time() -> f64 {
    START.with(|start| {
        start
            .get()
            .map_or(0.0, |start| start.elapsed().as_secs_f64())
    })
}

/// A future returned by `next_frame()`. The first poll presents the frame and
/// returns `Pending`; the following poll (on the next `RedrawRequested`)
/// returns `Ready`, letting the async main loop advance by one frame.
pub struct NextFrame {
    presented: bool,
}

impl Future for NextFrame {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.presented {
            Poll::Ready(())
        } else {
            self.presented = true;
            render::present();
            Poll::Pending
        }
    }
}

pub fn next_frame() -> NextFrame {
    NextFrame { presented: false }
}

struct NoopWaker;

impl Wake for NoopWaker {
    fn wake(self: Arc<Self>) {}
    fn wake_by_ref(self: &Arc<Self>) {}
}

fn update_metrics(window: &Window, physical: winit::dpi::PhysicalSize<u32>) {
    let scale = window.scale_factor() as f32;
    DPI.with(|dpi| dpi.set(scale.max(0.0001)));
    render::set_screen_size(
        physical.width as f32 / scale.max(0.0001),
        physical.height as f32 / scale.max(0.0001),
    );
}

enum WindowAction {
    None,
    Close,
    Redraw,
}

/// Apply an event that behaves the same on desktop and Android.
pub(crate) fn window() -> Option<Arc<Window>> {
    WINDOW.with(|slot| slot.borrow().clone())
}

fn handle_window_event(event: WindowEvent, window: &Window) -> WindowAction {
    ui::on_window_event(window, &event);
    let egui_owns_pointer = matches!(
        event,
        WindowEvent::MouseInput { .. } | WindowEvent::Touch(_) | WindowEvent::MouseWheel { .. }
    ) && ui::wants_pointer();
    match event {
        WindowEvent::CloseRequested => WindowAction::Close,
        WindowEvent::Resized(size) => {
            if size.width > 0 && size.height > 0 {
                update_metrics(window, size);
                render::resize(size.width, size.height);
                window.request_redraw();
            }
            WindowAction::None
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            let size = window.inner_size();
            update_metrics(window, size);
            render::resize(size.width, size.height);
            window.request_redraw();
            WindowAction::None
        }
        WindowEvent::KeyboardInput { event, .. } => {
            if !ui::wants_keyboard() {
                input::handle_key_event(&event);
            }
            WindowAction::None
        }
        WindowEvent::Ime(winit::event::Ime::Commit(text)) => {
            input::handle_text(&text);
            WindowAction::None
        }
        WindowEvent::CursorMoved { position, .. } => {
            let scale = window.scale_factor();
            input::handle_cursor(position.x / scale, position.y / scale);
            WindowAction::None
        }
        WindowEvent::MouseInput { state, button, .. } => {
            if !egui_owns_pointer {
                input::handle_mouse_button(button, state);
            }
            WindowAction::None
        }
        WindowEvent::MouseWheel { delta, .. } => {
            if !egui_owns_pointer {
                input::handle_wheel(delta);
            }
            WindowAction::None
        }
        WindowEvent::Touch(touch) => {
            if !egui_owns_pointer {
                input::handle_touch(
                    touch.id,
                    touch.phase,
                    touch.location.x,
                    touch.location.y,
                    window.scale_factor(),
                );
            }
            WindowAction::None
        }
        WindowEvent::RedrawRequested => WindowAction::Redraw,
        _ => WindowAction::None,
    }
}

fn poll_frame<F: Future<Output = ()>>(future: &mut Pin<Box<F>>, waker: &Waker) {
    let now = Instant::now();
    let delta = now.saturating_duration_since(LAST_FRAME.with(|last| last.get()));
    FRAME_TIME.with(|time| time.set(delta.as_secs_f32()));
    LAST_FRAME.with(|last| last.set(now));

    input::begin_frame();
    render::begin_frame();
    let mut cx = Context::from_waker(waker);
    let _ = future.as_mut().poll(&mut cx);
}

/// App-private files directory reported by the Android activity.
#[cfg(target_os = "android")]
pub fn android_data_dir() -> Option<std::path::PathBuf> {
    ANDROID_APP.get().and_then(|app| app.internal_data_path())
}

/// Make the existing relative asset paths (`data/hoi4/...`) resolve on Android.
///
/// External storage is preferred when present because `adb push` can write
/// there without root; otherwise the app-private internal directory is used.
#[cfg(target_os = "android")]
fn prepare_android_storage(app: &AndroidApp) {
    let Some(directory) = app
        .external_data_path()
        .or_else(|| app.internal_data_path())
    else {
        return;
    };
    if let Err(error) = std::fs::create_dir_all(&directory) {
        eprintln!("[vulkan] cannot create Android data directory: {error}");
        return;
    }
    if let Err(error) = std::env::set_current_dir(&directory) {
        eprintln!("[vulkan] cannot use Android data directory: {error}");
    }
}

/// Run the async game future inside a winit event loop backed by the Vulkan
/// (wgpu) renderer.
pub fn run(conf: Conf, future: impl Future<Output = ()> + 'static) {
    let event_loop = EventLoop::new().expect("failed to create window event loop");
    let window = WindowBuilder::new()
        .with_title(conf.window_title.clone())
        .with_inner_size(LogicalSize::new(
            conf.window_width.max(1) as f64,
            conf.window_height.max(1) as f64,
        ))
        .with_resizable(conf.window_resizable)
        .build(&event_loop)
        .expect("failed to create window");
    let window = Arc::new(window);
    WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
    ui::attach(&window);

    // Text input on winit 0.29 arrives through IME commit events.
    window.set_ime_allowed(true);

    let physical = window.inner_size();
    update_metrics(&window, physical);

    let gfx = Gfx::new(window.clone(), conf.sample_count.max(1) as u32);
    render::install(gfx);

    START.with(|start| start.set(Some(Instant::now())));
    LAST_FRAME.with(|last| last.set(Instant::now()));

    let waker = Waker::from(Arc::new(NoopWaker));
    let mut future = Box::pin(future);
    window.request_redraw();

    let result = event_loop.run(move |event, target| {
        if let Event::WindowEvent { event, .. } = event {
            match handle_window_event(event, &window) {
                WindowAction::Close => target.exit(),
                WindowAction::Redraw => poll_frame(&mut future, &waker),
                WindowAction::None => {}
            }
        }
    });

    if let Err(error) = result {
        eprintln!("[vulkan] event loop exited with error: {error}");
    }
}

/// Android entry point body. The native activity is created and destroyed
/// across app switches, so the Vulkan swapchain is recreated on every
/// `Resumed` while the device, textures and game state stay alive.
#[cfg(target_os = "android")]
pub fn run_android(
    app: AndroidApp,
    conf: Conf,
    future: impl Future<Output = ()> + 'static,
) {
    use winit::event_loop::EventLoopBuilder;
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let _ = ANDROID_APP.set(app.clone());
    prepare_android_storage(&app);

    let event_loop = EventLoopBuilder::new()
        .with_android_app(app)
        .build()
        .expect("failed to create Android event loop");

    let waker = Waker::from(Arc::new(NoopWaker));
    let mut future = Box::pin(future);
    let mut gfx_ready = false;
    let mut current: Option<Arc<Window>> = None;

    let result = event_loop.run(move |event, target| match event {
        Event::Resumed => {
            let window = Arc::new(
                WindowBuilder::new()
                    .with_title(conf.window_title.clone())
                    .with_resizable(conf.window_resizable)
                    .build(target)
                    .expect("failed to create Android window"),
            );
            // Text input on winit 0.29 arrives through IME commit events.
            window.set_ime_allowed(true);

            if gfx_ready {
                render::attach_surface(window.clone());
            } else {
                let gfx = Gfx::new(window.clone(), conf.sample_count.max(1) as u32);
                render::install(gfx);
                gfx_ready = true;
                START.with(|start| start.set(Some(Instant::now())));
            }

            let physical = window.inner_size();
            update_metrics(&window, physical);
            LAST_FRAME.with(|last| last.set(Instant::now()));
            WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
            ui::attach(&window);
            window.request_redraw();
            current = Some(window);
        }
        Event::Suspended => {
            // The native window is destroyed after this callback: drop the
            // swapchain and our window handle before it returns.
            render::detach_surface();
            ui::detach();
            WINDOW.with(|slot| *slot.borrow_mut() = None);
            current = None;
        }
        Event::WindowEvent { event, .. } => {
            let Some(window) = current.as_ref() else {
                return;
            };
            match handle_window_event(event, window) {
                WindowAction::Close => target.exit(),
                WindowAction::Redraw => poll_frame(&mut future, &waker),
                WindowAction::None => {}
            }
        }
        _ => {}
    });

    if let Err(error) = result {
        eprintln!("[vulkan] Android event loop exited with error: {error}");
    }
}

pub(crate) fn set_keyboard_visible(show: bool) {
    WINDOW.with(|slot| {
        if let Some(window) = slot.borrow().as_ref() {
            window.set_ime_allowed(show);
            #[cfg(target_os = "android")]
            window.set_ime_cursor_area(
                winit::dpi::PhysicalPosition::new(0, 0),
                winit::dpi::PhysicalSize::new(1, 1),
            );
        }
    });
}

pub(crate) fn request_redraw() {
    WINDOW.with(|slot| {
        if let Some(window) = slot.borrow().as_ref() {
            window.request_redraw();
        }
    });
}

/// Set the scissor rectangle in physical framebuffer pixels.
/// `None` resets clipping to the whole surface.
pub fn set_scissor(rect: Option<(i32, i32, i32, i32)>) {
    render::set_scissor_px(rect);
}
