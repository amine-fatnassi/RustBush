//! Draws egui on the CPU. No GPU driver is loaded, which is where nearly all of a small
//! GPU window's memory goes; the app only redraws when something changes, so this is cheap.
use egui::{epaint::{ImageData, Primitive, Vertex}, ClippedPrimitive, Color32, TextureId, TexturesDelta};
use std::collections::HashMap;

struct Texture {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

/// Pixels are premultiplied 0xAARRGGBB, which both GDI and layered windows take directly.
#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
    pub px: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

impl Raster {
    pub fn resize(&mut self, w: usize, h: usize) {
        if (w, h) != (self.w, self.h) {
            self.px = vec![0; w * h];
            (self.w, self.h) = (w, h);
        }
    }

    pub fn paint(&mut self, prims: &[ClippedPrimitive], delta: &TexturesDelta, scale: f32, clear: u32) {
        self.update(delta);
        self.px.fill(clear);
        for p in prims {
            let Primitive::Mesh(mesh) = &p.primitive else { continue };
            let Some(tex) = self.textures.get(&mesh.texture_id) else { continue };
            let c = p.clip_rect;
            let clip = [
                (c.min.x * scale).round().clamp(0.0, self.w as f32) as i32,
                (c.min.y * scale).round().clamp(0.0, self.h as f32) as i32,
                (c.max.x * scale).round().clamp(0.0, self.w as f32) as i32,
                (c.max.y * scale).round().clamp(0.0, self.h as f32) as i32,
            ];
            // Text is laid out on whole pixels, so only pictures need smoothing.
            let smooth = mesh.texture_id != TextureId::default();
            for t in mesh.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|i| {
                    let mut v: Vertex = mesh.vertices[t[i] as usize];
                    v.pos.x *= scale;
                    v.pos.y *= scale;
                    v
                });
                triangle(&mut self.px, self.w, tex, clip, v, smooth);
            }
        }
        self.free(delta);
    }

    /// Textures must be taken from every frame, even one that is never painted.
    pub fn update(&mut self, delta: &TexturesDelta) {
        for (id, d) in delta.set.iter().flat_map(|(id, all)| all.iter().map(move |d| (id, d))) {
            let ImageData::Color(img) = &d.image;
            let [w, h] = img.resolution();
            match d.pos {
                None => {
                    self.textures.insert(*id, Texture { w, h, px: img.pixels().to_vec() });
                }
                Some([x, y]) => {
                    if let Some(t) = self.textures.get_mut(id) {
                        for row in 0..h {
                            let at = (y + row) * t.w + x;
                            t.px[at..at + w].copy_from_slice(&img.pixels()[row * w..(row + 1) * w]);
                        }
                    }
                }
            }
        }
    }

    pub fn free(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }
}

#[inline]
fn blend(dst: &mut u32, r: u32, g: u32, b: u32, a: u32) {
    if a == 255 {
        *dst = 0xFF00_0000 | r << 16 | g << 8 | b;
        return;
    }
    if a | r | g | b == 0 {
        return;
    }
    let k = 256 - (a + (a >> 7)); // 0..=256
    let d = *dst;
    let rb = ((d & 0x00FF_00FF) * k >> 8) & 0x00FF_00FF;
    let ag = ((d >> 8) & 0x00FF_00FF) * k & 0xFF00_FF00;
    // Saturate per channel: rounding may exceed 255 by one.
    let ch = |s: u32, add: u32| ((((rb | ag) >> s) & 255) + add).min(255) << s;
    *dst = ch(24, a) | ch(16, r) | ch(8, g) | ch(0, b);
}

fn triangle(px: &mut [u32], width: usize, tex: &Texture, clip: [i32; 4], v: [Vertex; 3], smooth: bool) {
    let p = v.map(|v| (v.pos.x, v.pos.y));
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
    if area.abs() < 1e-6 {
        return;
    }
    let top = p.iter().fold(f32::MAX, |m, q| m.min(q.1));
    let bottom = p.iter().fold(f32::MIN, |m, q| m.max(q.1));
    let y0 = ((top - 0.5).ceil() as i32).max(clip[1]);
    let y1 = ((bottom - 0.5).ceil() as i32).min(clip[3]);
    if y0 >= y1 {
        return;
    }
    // Any attribute is a plane over the triangle: value at the origin plus x and y slopes.
    let plane = |a: [f32; 3]| {
        let dx = ((a[1] - a[0]) * (p[2].1 - p[0].1) - (a[2] - a[0]) * (p[1].1 - p[0].1)) / area;
        let dy = ((a[2] - a[0]) * (p[1].0 - p[0].0) - (a[1] - a[0]) * (p[2].0 - p[0].0)) / area;
        (a[0] - dx * p[0].0 - dy * p[0].1, dx, dy)
    };
    let flat_color = v[0].color == v[1].color && v[1].color == v[2].color;
    let flat_uv = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
    let color: [_; 4] = std::array::from_fn(|i| plane(v.map(|v| v.color.to_array()[i] as f32)));
    let (tw, th) = (tex.w as f32, tex.h as f32);
    let (u, w) = (plane(v.map(|v| v.uv.x * tw)), plane(v.map(|v| v.uv.y * th)));
    let texel = |x: i32, y: i32| tex.px[y.clamp(0, tex.h as i32 - 1) as usize * tex.w + x.clamp(0, tex.w as i32 - 1) as usize];
    let base = v[0].color.to_array().map(u32::from);
    let white = flat_uv && texel((v[0].uv.x * tw) as i32, (v[0].uv.y * th) as i32) == Color32::WHITE;

    for y in y0..y1 {
        let yc = y as f32 + 0.5;
        // Edges are always walked top to bottom, so triangles sharing an edge agree exactly on
        // where it falls: no gaps, and no pixel blended twice.
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = if (p[a].1, p[a].0) <= (p[b].1, p[b].0) { (p[a], p[b]) } else { (p[b], p[a]) };
            if a.1 <= yc && yc < b.1 {
                let x = a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0);
                left = left.min(x);
                right = right.max(x);
            }
        }
        let x0 = ((left - 0.5).ceil() as i32).max(clip[0]);
        let x1 = ((right - 0.5).ceil() as i32).min(clip[2]);
        if x0 >= x1 {
            continue;
        }
        let row = &mut px[y as usize * width + x0 as usize..y as usize * width + x1 as usize];
        if white && flat_color {
            let [r, g, b, a] = base;
            if a == 255 {
                row.fill(0xFF00_0000 | r << 16 | g << 8 | b);
            } else {
                row.iter_mut().for_each(|d| blend(d, r, g, b, a));
            }
            continue;
        }
        for (i, d) in row.iter_mut().enumerate() {
            let xc = (x0 + i as i32) as f32 + 0.5;
            let at = |q: (f32, f32, f32)| q.0 + q.1 * xc + q.2 * yc;
            let c = if flat_color { base } else { color.map(|q| (at(q) + 0.5).clamp(0.0, 255.0) as u32) };
            if white {
                blend(d, c[0], c[1], c[2], c[3]);
                continue;
            }
            let (tu, tv) = (at(u), at(w));
            let t = if smooth {
                let (fu, fv) = (tu - 0.5, tv - 0.5);
                let (iu, iv) = (fu.floor(), fv.floor());
                let (wx, wy) = (((fu - iu) * 256.0) as u32, ((fv - iv) * 256.0) as u32);
                let q = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| texel(iu as i32 + a, iv as i32 + b).to_array());
                std::array::from_fn(|k| {
                    let hi = q[0][k] as u32 * (256 - wx) + q[1][k] as u32 * wx;
                    let lo = q[2][k] as u32 * (256 - wx) + q[3][k] as u32 * wx;
                    (hi * (256 - wy) + lo * wy) >> 16
                })
            } else {
                texel(tu.floor() as i32, tv.floor() as i32).to_array().map(u32::from)
            };
            let m = |i: usize| (c[i] * t[i] + 127) / 255;
            blend(d, m(0), m(1), m(2), m(3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Mesh, Rect};

    fn draw(meshes: Vec<Mesh>, clear: u32) -> Raster {
        let mut r = Raster::default();
        r.resize(20, 20);
        r.textures.insert(TextureId::default(), Texture { w: 1, h: 1, px: vec![Color32::WHITE] });
        let prims: Vec<_> = meshes.into_iter()
            .map(|m| ClippedPrimitive { clip_rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 20.0)), primitive: Primitive::Mesh(m) }).collect();
        r.paint(&prims, &Default::default(), 1.0, clear);
        r
    }

    #[test]
    fn half_transparent_quad_covers_each_pixel_once() {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(3.0, 4.0), pos2(17.0, 13.0)), Color32::from_rgba_premultiplied(100, 0, 0, 128));
        let r = draw(vec![m], 0xFF00_0000);
        for y in 0..20 {
            for x in 0..20 {
                let inside = (3..17).contains(&x) && (4..13).contains(&y);
                assert_eq!(r.px[y * 20 + x] >> 16 & 255, if inside { 100 } else { 0 }, "{x},{y}");
            }
        }
    }

    #[test]
    fn keeps_transparency_for_overlays() {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 20.0)), Color32::from_rgba_premultiplied(50, 60, 70, 128));
        let r = draw(vec![m], 0);
        assert_eq!((r.px[0], r.px[15]), (0x8032_3C46, 0));
    }
}
