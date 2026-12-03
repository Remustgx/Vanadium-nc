//! Off-screen capture: one egui frame drawn by the CPU into a PNG,
//! without a window or a GPU (for visual review of the layouts).

use eframe::egui::{self, epaint, Color32, ImageData, TextureId};
use std::collections::HashMap;

/// Textures known to the renderer (font atlas, images), updated by each frame.
#[derive(Default)]
pub struct Raster {
    tex: HashMap<TextureId, (usize, usize, Vec<Color32>)>,
}

fn pixels(img: &ImageData) -> (usize, usize, Vec<Color32>) {
    match img {
        ImageData::Color(c) => (c.size[0], c.size[1], c.pixels.clone()),
        ImageData::Font(f) => (f.size[0], f.size[1], f.srgba_pixels(None).collect()),
    }
}

impl Raster {
    /// Applies the texture changes of a frame.
    pub fn update(&mut self, delta: &egui::TexturesDelta) {
        for (id, d) in &delta.set {
            let (w, h, px) = pixels(&d.image);
            match d.pos {
                None => {
                    self.tex.insert(*id, (w, h, px));
                }
                Some([x0, y0]) => {
                    if let Some((tw, _, t)) = self.tex.get_mut(id) {
                        for y in 0..h {
                            for x in 0..w {
                                if let Some(p) = t.get_mut((y0 + y) * *tw + x0 + x) {
                                    *p = px[y * w + x];
                                }
                            }
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            self.tex.remove(id);
        }
    }

    /// Draws the frame: `w` x `h` pixels, premultiplied alpha in gamma space (like egui_glow).
    pub fn draw(
        &self,
        prims: &[egui::ClippedPrimitive],
        w: usize,
        h: usize,
        ppp: f32,
        bg: Color32,
    ) -> image::RgbaImage {
        let mut buf = vec![[bg.r() as f32, bg.g() as f32, bg.b() as f32]; w * h];
        for p in prims {
            let epaint::Primitive::Mesh(m) = &p.primitive else {
                continue;
            };
            let clip = p.clip_rect;
            let (cx0, cy0) = (
                (clip.min.x * ppp).max(0.0) as usize,
                (clip.min.y * ppp).max(0.0) as usize,
            );
            let (cx1, cy1) = (
                ((clip.max.x * ppp).ceil() as usize).min(w),
                ((clip.max.y * ppp).ceil() as usize).min(h),
            );
            let tex = self.tex.get(&m.texture_id);
            for t in m.indices.as_chunks::<3>().0 {
                let v = [
                    &m.vertices[t[0] as usize],
                    &m.vertices[t[1] as usize],
                    &m.vertices[t[2] as usize],
                ];
                let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * ppp, v.pos.y * ppp)).collect();
                let area =
                    (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if area.abs() < 1e-6 {
                    continue;
                }
                let minx = (p
                    .iter()
                    .map(|q| q.0)
                    .fold(f32::MAX, f32::min)
                    .floor()
                    .max(cx0 as f32)) as usize;
                let maxx = (p
                    .iter()
                    .map(|q| q.0)
                    .fold(f32::MIN, f32::max)
                    .ceil()
                    .min(cx1 as f32)) as usize;
                let miny = (p
                    .iter()
                    .map(|q| q.1)
                    .fold(f32::MAX, f32::min)
                    .floor()
                    .max(cy0 as f32)) as usize;
                let maxy = (p
                    .iter()
                    .map(|q| q.1)
                    .fold(f32::MIN, f32::max)
                    .ceil()
                    .min(cy1 as f32)) as usize;
                for y in miny..maxy {
                    for x in minx..maxx {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let e = |a: (f32, f32), b: (f32, f32)| {
                            (b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0)
                        };
                        let (w0, w1, w2) = (
                            e(p[1], p[2]) / area,
                            e(p[2], p[0]) / area,
                            e(p[0], p[1]) / area,
                        );
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let ch = |f: fn(&Color32) -> u8| {
                            w0 * f(&v[0].color) as f32
                                + w1 * f(&v[1].color) as f32
                                + w2 * f(&v[2].color) as f32
                        };
                        let mut c = [
                            ch(Color32::r),
                            ch(Color32::g),
                            ch(Color32::b),
                            ch(Color32::a),
                        ];
                        if let Some((tw, th, tp)) = tex {
                            let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                            let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                            let tx = ((u * *tw as f32) as usize).min(tw - 1);
                            let ty = ((vv * *th as f32) as usize).min(th - 1);
                            let s = tp[ty * tw + tx];
                            for (k, sv) in [s.r(), s.g(), s.b(), s.a()].into_iter().enumerate() {
                                c[k] *= sv as f32 / 255.0;
                            }
                        }
                        let d = &mut buf[y * w + x];
                        let ia = 1.0 - c[3] / 255.0;
                        for k in 0..3 {
                            d[k] = c[k] + d[k] * ia;
                        }
                    }
                }
            }
        }
        let mut img = image::RgbaImage::new(w as u32, h as u32);
        for (i, px) in img.pixels_mut().enumerate() {
            let d = buf[i];
            *px = image::Rgba([
                d[0].clamp(0.0, 255.0) as u8,
                d[1].clamp(0.0, 255.0) as u8,
                d[2].clamp(0.0, 255.0) as u8,
                255,
            ]);
        }
        img
    }
}

/// Raw input of a screen of `w` x `h` points.
pub fn input(w: f32, h: f32, t: f64) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(w, h),
        )),
        time: Some(t),
        focused: true,
        ..Default::default()
    }
}
