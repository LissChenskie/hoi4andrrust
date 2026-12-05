//! `fontdue`-backed text rendering into a dynamically packed glyph atlas.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use fontdue::{Font as FontdueFont, FontSettings};

use crate::color::Color;
use crate::math::Rect;
use crate::render::{self, ATLAS_SIZE};

const DEFAULT_FONT_BYTES: &[u8] = include_bytes!("ProggyClean.ttf");

pub struct Font {
    inner: Arc<FontInner>,
}

struct FontInner {
    id: u64,
    font: FontdueFont,
}

impl Clone for Font {
    fn clone(&self) -> Self {
        Font {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl Font {
    fn load(bytes: &[u8]) -> Result<Font, String> {
        let font = FontdueFont::from_bytes(bytes, FontSettings::default())
            .map_err(|error| format!("failed to parse font: {error}"))?;
        let id = next_font_id();
        Ok(Font {
            inner: Arc::new(FontInner { id, font }),
        })
    }
}

pub fn load_ttf_font_from_bytes(bytes: &[u8]) -> Result<Font, String> {
    Font::load(bytes)
}

thread_local! {
    static FONTS: RefCell<Vec<Font>> = const { RefCell::new(Vec::new()) };
    static GLYPHS: RefCell<HashMap<(u64, char, u16), Glyph>> = RefCell::new(HashMap::new());
    static ATLAS: RefCell<Atlas> = RefCell::new(Atlas::new());
    static NEXT_FONT: RefCell<u64> = const { RefCell::new(1) };
}

fn next_font_id() -> u64 {
    NEXT_FONT.with(|id| {
        let mut id = id.borrow_mut();
        let value = *id;
        *id += 1;
        value
    })
}

fn default_font() -> Font {
    FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        if let Some(font) = fonts.first() {
            return font.clone();
        }
        let font = Font::load(DEFAULT_FONT_BYTES).expect("embedded default font is valid");
        fonts.push(font.clone());
        font
    })
}

#[derive(Clone)]
struct Glyph {
    uv: Rect,
    metrics: fontdue::Metrics,
}

pub(crate) struct GlyphUpload {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

struct Atlas {
    x: u32,
    y: u32,
    row_height: u32,
    pending: Vec<GlyphUpload>,
}

impl Atlas {
    fn new() -> Self {
        Self {
            x: 0,
            y: 0,
            row_height: 0,
            pending: Vec::new(),
        }
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width == 0 || height == 0 {
            return Some((0, 0));
        }
        // One pixel of padding keeps linear filtering from bleeding between
        // neighbours in the atlas.
        let padded_w = width + 2;
        let padded_h = height + 2;
        if padded_w > ATLAS_SIZE || padded_h > ATLAS_SIZE {
            return None;
        }
        if self.x + padded_w > ATLAS_SIZE {
            self.x = 0;
            self.y += self.row_height;
            self.row_height = 0;
        }
        if self.y + padded_h > ATLAS_SIZE {
            return None;
        }
        let (x, y) = (self.x, self.y);
        self.x += padded_w;
        self.row_height = self.row_height.max(padded_h);
        Some((x + 1, y + 1))
    }
}

fn cache_glyph(font: &Font, character: char, px: u32) -> Option<Glyph> {
    let key = (font.inner.id, character, px as u16);
    if let Some(glyph) = GLYPHS.with(|glyphs| glyphs.borrow().get(&key).cloned()) {
        return Some(glyph);
    }

    let (metrics, bitmap) = font.inner.font.rasterize(character, px as f32);
    let (width, height) = (metrics.width as u32, metrics.height as u32);

    let uv = ATLAS.with(|atlas| {
        let mut atlas = atlas.borrow_mut();
        let (x, y) = atlas.allocate(width, height)?;
        if width > 0 && height > 0 {
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for coverage in &bitmap {
                rgba.extend_from_slice(&[255, 255, 255, *coverage]);
            }
            atlas.pending.push(GlyphUpload {
                x,
                y,
                width,
                height,
                bytes: rgba,
            });
        }
        Some(Rect::new(
            x as f32 / ATLAS_SIZE as f32,
            y as f32 / ATLAS_SIZE as f32,
            width as f32 / ATLAS_SIZE as f32,
            height as f32 / ATLAS_SIZE as f32,
        ))
    })?;

    let glyph = Glyph { uv, metrics };
    GLYPHS.with(|glyphs| {
        glyphs.borrow_mut().insert(key, glyph.clone());
    });
    Some(glyph)
}

pub(crate) fn take_atlas_uploads() -> Vec<GlyphUpload> {
    ATLAS.with(|atlas| std::mem::take(&mut atlas.borrow_mut().pending))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TextDimensions {
    pub width: f32,
    pub height: f32,
    pub offset_y: f32,
}

pub struct TextParams<'a> {
    pub font: Option<&'a Font>,
    pub font_size: u16,
    pub font_scale: f32,
    pub font_scale_aspect: f32,
    pub rotation: f32,
    pub color: Color,
}

impl Default for TextParams<'_> {
    fn default() -> Self {
        Self {
            font: None,
            font_size: 20,
            font_scale: 1.0,
            font_scale_aspect: 1.0,
            rotation: 0.0,
            color: Color::WHITE,
        }
    }
}

fn with_font<T>(font: Option<&Font>, f: impl FnOnce(&Font) -> T) -> T {
    match font {
        Some(font) => f(font),
        None => {
            let default = default_font();
            f(&default)
        }
    }
}

pub fn measure_text(
    text: &str,
    font: Option<&Font>,
    font_size: u16,
    font_scale: f32,
) -> TextDimensions {
    if text.is_empty() {
        return TextDimensions::default();
    }
    let dpi = crate::window::screen_dpi_scale();
    let px = ((font_size as f32 * dpi).ceil() as u32).max(1);
    let scale = font_scale;
    with_font(font, |font| {
        let mut width = 0.0f32;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for character in text.chars() {
            let Some(glyph) = cache_glyph(font, character, px) else {
                continue;
            };
            let metrics = glyph.metrics;
            let offset_y = metrics.ymin as f32 * scale;
            min_y = min_y.min(offset_y);
            max_y = max_y.max(metrics.height as f32 * scale + offset_y);
            width += metrics.advance_width * scale;
        }
        if min_y == f32::MAX {
            return TextDimensions::default();
        }
        TextDimensions {
            width: width / dpi,
            height: (max_y - min_y) / dpi,
            offset_y: max_y / dpi,
        }
    })
}

pub fn draw_text(
    text: impl AsRef<str>,
    x: f32,
    y: f32,
    font_size: f32,
    color: Color,
) -> TextDimensions {
    draw_text_ex(
        text,
        x,
        y,
        TextParams {
            font_size: font_size.round().clamp(1.0, 256.0) as u16,
            color,
            ..Default::default()
        },
    )
}

pub fn draw_text_ex(
    text: impl AsRef<str>,
    x: f32,
    y: f32,
    params: TextParams<'_>,
) -> TextDimensions {
    let text = text.as_ref();
    if text.is_empty() {
        return TextDimensions::default();
    }
    let dpi = crate::window::screen_dpi_scale().max(0.0001);
    let px = ((params.font_size as f32 * dpi).ceil() as u32).max(1);
    let scale_x = params.font_scale * params.font_scale_aspect;
    let scale_y = params.font_scale;

    let atlas = render::atlas_texture();
    with_font(params.font, |font| {
        let mut cursor = 0.0f32;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for character in text.chars() {
            let Some(glyph) = cache_glyph(font, character, px) else {
                continue;
            };
            let metrics = glyph.metrics;
            let offset_x = metrics.xmin as f32 * scale_x / dpi;
            let offset_y = metrics.ymin as f32 * scale_y / dpi;
            let glyph_w = metrics.width as f32 * scale_x / dpi;
            let glyph_h = metrics.height as f32 * scale_y / dpi;
            if metrics.width > 0 && metrics.height > 0 {
                let dest = Rect::new(
                    x + cursor + offset_x,
                    y - glyph_h - offset_y,
                    glyph_w,
                    glyph_h,
                );
                render::push_textured_quad(atlas, dest, glyph.uv, params.color);
            }
            cursor += metrics.advance_width * scale_x / dpi;
            let top = (metrics.ymin as f32 + metrics.height as f32) * scale_y / dpi;
            let bottom = metrics.ymin as f32 * scale_y / dpi;
            min_y = min_y.min(bottom);
            max_y = max_y.max(top);
        }
        if min_y == f32::MAX {
            return TextDimensions::default();
        }
        TextDimensions {
            width: cursor,
            height: max_y - min_y,
            offset_y: max_y,
        }
    })
}

/// Kept for API compatibility; the atlas is grown lazily per glyph.
pub fn build_textures_atlas() {}
