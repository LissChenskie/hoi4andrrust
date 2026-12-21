//! Keyboard/mouse state fed by the winit event loop.

use std::cell::RefCell;
use std::collections::HashSet;

use winit::event::{ElementState, KeyEvent, MouseButton as WinitMouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};

use crate::math::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
pub enum KeyCode {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Key0,
    Key1,
    Key2,
    Key3,
    Key4,
    Key5,
    Key6,
    Key7,
    Key8,
    Key9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Space,
    Enter,
    Escape,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Tab,
    Left,
    Right,
    Up,
    Down,
    LeftShift,
    RightShift,
    LeftControl,
    RightControl,
    LeftAlt,
    RightAlt,
    LeftSuper,
    RightSuper,
    KpAdd,
    KpSubtract,
    KpMultiply,
    KpDivide,
    KpEnter,
    Kp0,
    Kp1,
    Kp2,
    Kp3,
    Kp4,
    Kp5,
    Kp6,
    Kp7,
    Kp8,
    Kp9,
    Minus,
    Equals,
    LBracket,
    RBracket,
    Semicolon,
    Apostrophe,
    Comma,
    Period,
    Slash,
    Backslash,
    Grave,
    CapsLock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Unknown,
}

#[derive(Default)]
struct Input {
    keys_down: HashSet<KeyCode>,
    keys_pressed: HashSet<KeyCode>,
    keys_released: HashSet<KeyCode>,
    mouse_down: HashSet<MouseButton>,
    mouse_pressed: HashSet<MouseButton>,
    mouse_released: HashSet<MouseButton>,
    mouse: Vec2,
    wheel_pending: Vec2,
    wheel_frame: Vec2,
    chars: Vec<char>,
    touches: std::collections::HashMap<u64, Touch>,
}

thread_local! {
    static INPUT: RefCell<Input> = RefCell::new(Input::default());
}

fn map_key(key: WinitKeyCode) -> Option<KeyCode> {
    use WinitKeyCode as V;
    Some(match key {
        V::KeyA => KeyCode::A,
        V::KeyB => KeyCode::B,
        V::KeyC => KeyCode::C,
        V::KeyD => KeyCode::D,
        V::KeyE => KeyCode::E,
        V::KeyF => KeyCode::F,
        V::KeyG => KeyCode::G,
        V::KeyH => KeyCode::H,
        V::KeyI => KeyCode::I,
        V::KeyJ => KeyCode::J,
        V::KeyK => KeyCode::K,
        V::KeyL => KeyCode::L,
        V::KeyM => KeyCode::M,
        V::KeyN => KeyCode::N,
        V::KeyO => KeyCode::O,
        V::KeyP => KeyCode::P,
        V::KeyQ => KeyCode::Q,
        V::KeyR => KeyCode::R,
        V::KeyS => KeyCode::S,
        V::KeyT => KeyCode::T,
        V::KeyU => KeyCode::U,
        V::KeyV => KeyCode::V,
        V::KeyW => KeyCode::W,
        V::KeyX => KeyCode::X,
        V::KeyY => KeyCode::Y,
        V::KeyZ => KeyCode::Z,
        V::Digit0 => KeyCode::Key0,
        V::Digit1 => KeyCode::Key1,
        V::Digit2 => KeyCode::Key2,
        V::Digit3 => KeyCode::Key3,
        V::Digit4 => KeyCode::Key4,
        V::Digit5 => KeyCode::Key5,
        V::Digit6 => KeyCode::Key6,
        V::Digit7 => KeyCode::Key7,
        V::Digit8 => KeyCode::Key8,
        V::Digit9 => KeyCode::Key9,
        V::F1 => KeyCode::F1,
        V::F2 => KeyCode::F2,
        V::F3 => KeyCode::F3,
        V::F4 => KeyCode::F4,
        V::F5 => KeyCode::F5,
        V::F6 => KeyCode::F6,
        V::F7 => KeyCode::F7,
        V::F8 => KeyCode::F8,
        V::F9 => KeyCode::F9,
        V::F10 => KeyCode::F10,
        V::F11 => KeyCode::F11,
        V::F12 => KeyCode::F12,
        V::Space => KeyCode::Space,
        V::Enter => KeyCode::Enter,
        V::Escape => KeyCode::Escape,
        V::Backspace => KeyCode::Backspace,
        V::Delete => KeyCode::Delete,
        V::Home => KeyCode::Home,
        V::End => KeyCode::End,
        V::PageUp => KeyCode::PageUp,
        V::PageDown => KeyCode::PageDown,
        V::Tab => KeyCode::Tab,
        V::ArrowLeft => KeyCode::Left,
        V::ArrowRight => KeyCode::Right,
        V::ArrowUp => KeyCode::Up,
        V::ArrowDown => KeyCode::Down,
        V::ShiftLeft => KeyCode::LeftShift,
        V::ShiftRight => KeyCode::RightShift,
        V::ControlLeft => KeyCode::LeftControl,
        V::ControlRight => KeyCode::RightControl,
        V::AltLeft => KeyCode::LeftAlt,
        V::AltRight => KeyCode::RightAlt,
        V::SuperLeft => KeyCode::LeftSuper,
        V::SuperRight => KeyCode::RightSuper,
        V::NumpadAdd => KeyCode::KpAdd,
        V::NumpadSubtract => KeyCode::KpSubtract,
        V::NumpadMultiply => KeyCode::KpMultiply,
        V::NumpadDivide => KeyCode::KpDivide,
        V::NumpadEnter => KeyCode::KpEnter,
        V::Numpad0 => KeyCode::Kp0,
        V::Numpad1 => KeyCode::Kp1,
        V::Numpad2 => KeyCode::Kp2,
        V::Numpad3 => KeyCode::Kp3,
        V::Numpad4 => KeyCode::Kp4,
        V::Numpad5 => KeyCode::Kp5,
        V::Numpad6 => KeyCode::Kp6,
        V::Numpad7 => KeyCode::Kp7,
        V::Numpad8 => KeyCode::Kp8,
        V::Numpad9 => KeyCode::Kp9,
        V::Minus => KeyCode::Minus,
        V::Equal => KeyCode::Equals,
        V::BracketLeft => KeyCode::LBracket,
        V::BracketRight => KeyCode::RBracket,
        V::Semicolon => KeyCode::Semicolon,
        V::Quote => KeyCode::Apostrophe,
        V::Comma => KeyCode::Comma,
        V::Period => KeyCode::Period,
        V::Slash => KeyCode::Slash,
        V::Backslash => KeyCode::Backslash,
        V::Backquote => KeyCode::Grave,
        V::CapsLock => KeyCode::CapsLock,
        _ => return None,
    })
}

fn map_mouse(button: WinitMouseButton) -> MouseButton {
    match button {
        WinitMouseButton::Left => MouseButton::Left,
        WinitMouseButton::Right => MouseButton::Right,
        WinitMouseButton::Middle => MouseButton::Middle,
        _ => MouseButton::Unknown,
    }
}

pub(crate) fn handle_key_event(event: &KeyEvent) {
    if let PhysicalKey::Code(code) = event.physical_key {
        if let Some(key) = map_key(code) {
            INPUT.with(|input| {
                let mut input = input.borrow_mut();
                match event.state {
                    ElementState::Pressed => {
                        if input.keys_down.insert(key) {
                            input.keys_pressed.insert(key);
                        }
                    }
                    ElementState::Released => {
                        if input.keys_down.remove(&key) {
                            input.keys_released.insert(key);
                        }
                    }
                }
            });
        }
    }

    // The OS has already applied the keyboard layout and shift state here.
    if event.state == ElementState::Pressed && !event.repeat {
        if let Some(text) = event.text.as_ref() {
            handle_text(text);
        }
    }
}

pub(crate) fn handle_mouse_button(button: WinitMouseButton, state: ElementState) {
    let button = map_mouse(button);
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        match state {
            ElementState::Pressed => {
                if input.mouse_down.insert(button) {
                    input.mouse_pressed.insert(button);
                }
            }
            ElementState::Released => {
                if input.mouse_down.remove(&button) {
                    input.mouse_released.insert(button);
                }
            }
        }
    });
}

pub(crate) fn handle_cursor(x: f64, y: f64) {
    INPUT.with(|input| {
        input.borrow_mut().mouse = Vec2::new(x as f32, y as f32);
    });
}

pub(crate) fn handle_wheel(delta: MouseScrollDelta) {
    let amount = match delta {
        MouseScrollDelta::LineDelta(x, y) => Vec2::new(x, y),
        MouseScrollDelta::PixelDelta(pos) => {
            Vec2::new(pos.x as f32 / 60.0, pos.y as f32 / 60.0)
        }
    };
    INPUT.with(|input| {
        input.borrow_mut().wheel_pending += amount;
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Started,
    Stationary,
    Moved,
    Ended,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub id: u64,
    pub phase: TouchPhase,
    pub position: Vec2,
}

pub(crate) fn handle_touch(
    id: u64,
    phase: winit::event::TouchPhase,
    x: f64,
    y: f64,
    scale: f64,
) {
    use winit::event::TouchPhase as W;
    let phase = match phase {
        W::Started => TouchPhase::Started,
        W::Moved => TouchPhase::Moved,
        W::Ended => TouchPhase::Ended,
        W::Cancelled => TouchPhase::Cancelled,
    };
    let position = Vec2::new((x / scale) as f32, (y / scale) as f32);
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        match phase {
            TouchPhase::Ended | TouchPhase::Cancelled => {
                input.touches.remove(&id);
            }
            _ => {
                input.touches.insert(id, Touch { id, phase, position });
            }
        }
    });
}

pub fn touches() -> Vec<Touch> {
    INPUT.with(|input| input.borrow().touches.values().copied().collect())
}

/// Text committed by the IME / keyboard for the current frame.
pub(crate) fn handle_text(text: &str) {
    INPUT.with(|input| {
        input.borrow_mut().chars.extend(text.chars());
    });
}

/// Called once at the start of every game frame.
pub(crate) fn begin_frame() {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        input.wheel_frame = input.wheel_pending;
        input.wheel_pending = Vec2::ZERO;
    });
}

/// Called after the frame has been presented.
pub(crate) fn end_frame() {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        input.keys_pressed.clear();
        input.keys_released.clear();
        input.mouse_pressed.clear();
        input.mouse_released.clear();
        input.chars.clear();
    });
}

/// Characters typed since the previous frame.
pub fn get_char_pressed() -> Option<char> {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        if input.chars.is_empty() {
            None
        } else {
            Some(input.chars.remove(0))
        }
    })
}

pub fn is_key_down(key: KeyCode) -> bool {
    INPUT.with(|input| input.borrow().keys_down.contains(&key))
}

pub fn is_key_pressed(key: KeyCode) -> bool {
    INPUT.with(|input| input.borrow().keys_pressed.contains(&key))
}

pub fn is_key_released(key: KeyCode) -> bool {
    INPUT.with(|input| input.borrow().keys_released.contains(&key))
}

pub fn is_mouse_button_down(button: MouseButton) -> bool {
    INPUT.with(|input| input.borrow().mouse_down.contains(&button))
}

pub fn is_mouse_button_pressed(button: MouseButton) -> bool {
    INPUT.with(|input| input.borrow().mouse_pressed.contains(&button))
}

pub fn is_mouse_button_released(button: MouseButton) -> bool {
    INPUT.with(|input| input.borrow().mouse_released.contains(&button))
}

/// Mouse position in logical (screen) coordinates.
pub fn mouse_position() -> (f32, f32) {
    INPUT.with(|input| {
        let input = input.borrow();
        (input.mouse.x, input.mouse.y)
    })
}

pub fn mouse_wheel() -> (f32, f32) {
    INPUT.with(|input| {
        let wheel = input.borrow().wheel_frame;
        (wheel.x, wheel.y)
    })
}
