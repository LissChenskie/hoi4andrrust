//! Straight-alpha RGBA colour, matching `macroquad::Color`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    #[inline]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    #[inline]
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self::from_rgba(r, g, b, 255)
    }

    #[inline]
    pub fn to_rgba(&self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }
}

impl Default for Color {
    #[inline]
    fn default() -> Self {
        Self::WHITE
    }
}

pub const WHITE: Color = Color::WHITE;
pub const BLACK: Color = Color::BLACK;
pub const TRANSPARENT: Color = Color::TRANSPARENT;
pub const RED: Color = Color::RED;
pub const GREEN: Color = Color::GREEN;
pub const BLUE: Color = Color::BLUE;
pub const YELLOW: Color = Color::YELLOW;
pub const ORANGE: Color = Color::ORANGE;
pub const PINK: Color = Color::PINK;
pub const PURPLE: Color = Color::PURPLE;
pub const VIOLET: Color = Color::VIOLET;
pub const SKYBLUE: Color = Color::SKYBLUE;
pub const LIME: Color = Color::LIME;
pub const GRAY: Color = Color::GRAY;
pub const DARKGRAY: Color = Color::DARKGRAY;
pub const LIGHTGRAY: Color = Color::LIGHTGRAY;
pub const BROWN: Color = Color::BROWN;
pub const BEIGE: Color = Color::BEIGE;
pub const MAROON: Color = Color::MAROON;
pub const NAVY: Color = Color::NAVY;
pub const TEAL: Color = Color::TEAL;
pub const OLIVE: Color = Color::OLIVE;
pub const DARKGREEN: Color = Color::DARKGREEN;
pub const DARKBLUE: Color = Color::DARKBLUE;
pub const DARKPURPLE: Color = Color::DARKPURPLE;
pub const DARKBROWN: Color = Color::DARKBROWN;
pub const GOLD: Color = Color::GOLD;

impl Color {
    pub const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Color = Color::new(0.0, 0.0, 0.0, 1.0);
    pub const TRANSPARENT: Color = Color::new(0.0, 0.0, 0.0, 0.0);
    pub const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
    pub const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);
    pub const BLUE: Color = Color::new(0.0, 0.0, 1.0, 1.0);
    pub const YELLOW: Color = Color::new(1.0, 1.0, 0.0, 1.0);
    pub const ORANGE: Color = Color::new(1.0, 0.5, 0.0, 1.0);
    pub const PINK: Color = Color::new(1.0, 0.0, 0.5, 1.0);
    pub const PURPLE: Color = Color::new(0.5, 0.0, 0.5, 1.0);
    pub const VIOLET: Color = Color::new(0.5, 0.0, 1.0, 1.0);
    pub const SKYBLUE: Color = Color::new(0.5, 0.75, 1.0, 1.0);
    pub const LIME: Color = Color::new(0.0, 1.0, 0.0, 1.0);
    pub const GRAY: Color = Color::new(0.5, 0.5, 0.5, 1.0);
    pub const DARKGRAY: Color = Color::new(0.25, 0.25, 0.25, 1.0);
    pub const LIGHTGRAY: Color = Color::new(0.75, 0.75, 0.75, 1.0);
    pub const BROWN: Color = Color::new(0.5, 0.25, 0.0, 1.0);
    pub const BEIGE: Color = Color::new(0.85, 0.78, 0.65, 1.0);
    pub const MAROON: Color = Color::new(0.5, 0.0, 0.0, 1.0);
    pub const NAVY: Color = Color::new(0.0, 0.0, 0.5, 1.0);
    pub const TEAL: Color = Color::new(0.0, 0.5, 0.5, 1.0);
    pub const OLIVE: Color = Color::new(0.5, 0.5, 0.0, 1.0);
    pub const DARKGREEN: Color = Color::new(0.0, 0.5, 0.0, 1.0);
    pub const DARKBLUE: Color = Color::new(0.0, 0.0, 0.5, 1.0);
    pub const DARKPURPLE: Color = Color::new(0.3, 0.0, 0.3, 1.0);
    pub const DARKBROWN: Color = Color::new(0.3, 0.15, 0.0, 1.0);
    pub const GOLD: Color = Color::new(1.0, 0.84, 0.0, 1.0);
}
