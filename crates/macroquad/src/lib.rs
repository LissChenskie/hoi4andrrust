//! A small Vulkan (`wgpu`) based reimplementation of the parts of `macroquad`
//! that HOI4 Mobile uses. The goal is a drop-in `use macroquad::prelude::*;`
//! replacement so the whole game renders through Vulkan on Windows and Android.
//!
//! This is intentionally a 2D immediate-mode renderer: every draw call appends
//! textured triangles to a per-frame batch, which is uploaded and submitted
//! once per `next_frame()`. Solid colours sample a 1x1 white texture, text uses
//! a dynamically packed glyph atlas, and every other texture keeps its own bind
//! group. Batches are split only when the bound texture or the scissor changes.

pub mod color;
pub mod input;
pub mod math;
pub mod miniquad;
pub mod render;
pub mod text;
pub mod texture;
pub mod window;

pub use crate::color::Color;
pub use crate::input::*;
pub use crate::math::{vec2, Rect, Vec2};
pub use crate::render::{
    clear_background, draw_circle, draw_circle_lines, draw_line, draw_rectangle,
    draw_rectangle_lines, draw_triangle,
};
pub use crate::text::{
    draw_text, draw_text_ex, load_ttf_font_from_bytes, measure_text, Font, TextDimensions,
    TextParams,
};
pub use crate::texture::{
    draw_texture_ex, DrawTextureParams, FilterMode, Image, Texture2D,
};
pub use crate::window::{
    get_frame_time, get_time, next_frame, screen_dpi_scale, screen_height, screen_width, Conf,
};

pub mod prelude {
    pub use crate::color::*;
    pub use crate::input::*;
    pub use crate::math::{vec2, Rect, Vec2};
    pub use crate::render::{
        clear_background, draw_circle, draw_circle_lines, draw_line, draw_rectangle,
        draw_rectangle_lines, draw_triangle,
    };
    pub use crate::text::{
        draw_text, draw_text_ex, load_ttf_font_from_bytes, measure_text, Font, TextDimensions,
        TextParams,
    };
    pub use crate::texture::{
        draw_texture_ex, DrawTextureParams, FilterMode, Image, Texture2D,
    };
    pub use crate::window::{
        get_frame_time, get_time, next_frame, screen_dpi_scale, screen_height, screen_width, Conf,
    };
}
