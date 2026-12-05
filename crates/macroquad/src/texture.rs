//! Texture handles and the `draw_texture_ex` drawing helper.

use std::fmt;
use std::sync::Arc;

use crate::color::Color;
use crate::math::{vec2, Rect, Vec2};
use crate::render;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterMode {
    Nearest,
    Linear,
}

/// Raw RGBA8 image data, mirroring `macroquad::Image`.
pub struct Image {
    pub width: u16,
    pub height: u16,
    pub bytes: Vec<u8>,
}

impl Image {
    pub fn new(width: u16, height: u16, bytes: Vec<u8>) -> Self {
        Self {
            width,
            height,
            bytes,
        }
    }

    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }
}

struct TextureInner {
    id: u64,
    width: u32,
    height: u32,
}

impl Drop for TextureInner {
    fn drop(&mut self) {
        render::queue_texture_delete(self.id);
    }
}

/// A GPU texture. Clones share the same GPU allocation and free it when the
/// last handle is dropped.
#[derive(Clone)]
pub struct Texture2D {
    inner: Arc<TextureInner>,
}

impl fmt::Debug for Texture2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Texture2D")
            .field("id", &self.inner.id)
            .field("width", &self.inner.width)
            .field("height", &self.inner.height)
            .finish()
    }
}

impl PartialEq for Texture2D {
    fn eq(&self, other: &Self) -> bool {
        self.inner.id == other.inner.id
    }
}

impl Texture2D {
    pub fn from_rgba8(width: u16, height: u16, bytes: &[u8]) -> Texture2D {
        let id = render::create_texture(
            width as u32,
            height as u32,
            bytes,
            FilterMode::Linear,
        );
        Texture2D {
            inner: Arc::new(TextureInner {
                id,
                width: width as u32,
                height: height as u32,
            }),
        }
    }

    pub fn set_filter(&self, filter: FilterMode) {
        render::set_texture_filter(self.inner.id, filter);
    }

    pub fn width(&self) -> f32 {
        self.inner.width as f32
    }

    pub fn height(&self) -> f32 {
        self.inner.height as f32
    }

    pub fn size(&self) -> Vec2 {
        vec2(self.width(), self.height())
    }

    /// Replace a sub-rectangle of the texture from an RGBA8 image.
    pub fn update_part(
        &self,
        image: &Image,
        x_offset: i32,
        y_offset: i32,
        width: i32,
        height: i32,
    ) {
        let width = width.min(image.width as i32);
        let height = height.min(image.height as i32);
        if width <= 0 || height <= 0 || x_offset < 0 || y_offset < 0 {
            return;
        }
        let (width, height) = (width as usize, height as usize);
        let image_width = image.width as usize;
        let mut tightly_packed = Vec::with_capacity(width * height * 4);
        for row in 0..height {
            let start = (row * image_width) * 4;
            let end = start + width * 4;
            if end > image.bytes.len() {
                return;
            }
            tightly_packed.extend_from_slice(&image.bytes[start..end]);
        }
        render::update_texture(
            self.inner.id,
            x_offset as u32,
            y_offset as u32,
            width as u32,
            height as u32,
            &tightly_packed,
        );
    }
}

/// Parameters for [`draw_texture_ex`].
#[derive(Clone, Copy, Debug)]
pub struct DrawTextureParams {
    pub dest_size: Option<Vec2>,
    pub source: Option<Rect>,
    pub rotation: f32,
    pub pivot: Option<Vec2>,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for DrawTextureParams {
    fn default() -> Self {
        Self {
            dest_size: None,
            source: None,
            rotation: 0.0,
            pivot: None,
            flip_x: false,
            flip_y: false,
        }
    }
}

pub fn draw_texture_ex(
    texture: &Texture2D,
    x: f32,
    y: f32,
    color: Color,
    params: DrawTextureParams,
) {
    let (tex_w, tex_h) = (texture.inner.width as f32, texture.inner.height as f32);
    if tex_w <= 0.0 || tex_h <= 0.0 {
        return;
    }
    let dest_size = params.dest_size.unwrap_or_else(|| vec2(tex_w, tex_h));
    let source = params
        .source
        .unwrap_or_else(|| Rect::new(0.0, 0.0, tex_w, tex_h));
    if source.w <= 0.0 || source.h <= 0.0 || dest_size.x <= 0.0 || dest_size.y <= 0.0 {
        return;
    }

    let mut u0 = source.x / tex_w;
    let mut v0 = source.y / tex_h;
    let mut u1 = (source.x + source.w) / tex_w;
    let mut v1 = (source.y + source.h) / tex_h;
    if params.flip_x {
        std::mem::swap(&mut u0, &mut u1);
    }
    if params.flip_y {
        std::mem::swap(&mut v0, &mut v1);
    }

    render::push_textured_quad_rotated(
        texture.inner.id,
        Rect::new(x, y, dest_size.x, dest_size.y),
        Rect::new(u0, v0, u1 - u0, v1 - v0),
        color,
        params.rotation,
        params.pivot,
    );
}
