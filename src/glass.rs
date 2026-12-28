//! CPU port of the core glass shader in ybouane/liquidglass (src/shaders.ts).
//! Pixels are 0x00RRGGBB, the layout of a 32-bit DIB section (not COLORREF).

#[derive(Clone, Copy)]
pub struct Glass {
    pub radius: f32,   // corner radius, px
    pub z_radius: f32, // bevel depth, px
    pub refraction: f32,
    pub chroma: f32,
    pub edge_highlight: f32,
    pub specular: f32,
    pub fresnel: f32,
    pub brightness: f32, // -0.5..0.5
    pub saturation: f32, // -1..1
    pub tint: f32,
    pub blur_px: usize,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            radius: 40.0,
            z_radius: 40.0,
            refraction: 1.8,
            chroma: 0.35,
            edge_highlight: 0.05,
            specular: 0.0,
            fresnel: 1.0,
            brightness: 0.0,
            saturation: 0.0,
            tint: 0.0,
            blur_px: 3,
        }
    }
}

fn sdf(x: f32, y: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let (qx, qy) = (x.abs() - hw + r, y.abs() - hh + r);
    qx.max(qy).min(0.0) + qx.max(0.0).hypot(qy.max(0.0)) - r
}

fn bevel(d: f32, z: f32) -> f32 {
    if d <= 0.0 {
        0.0
    } else if d >= z {
        z
    } else {
        (d * (2.0 * z - d)).sqrt()
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = v.iter().map(|c| c * c).sum::<f32>().sqrt();
    v.map(|c| c / len)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Bilinear sample, clamped to the image. Returns RGB in 0..1.
fn sample(img: &[u32], w: usize, h: usize, x: f32, y: f32) -> [f32; 3] {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let (a, b) = (img[y0 * w + x0], img[y0 * w + x1]);
    let (c, d) = (img[y1 * w + x0], img[y1 * w + x1]);
    [16, 8, 0].map(|s| {
        let v = |p: u32| ((p >> s) & 0xff) as f32;
        let top = v(a) + (v(b) - v(a)) * fx;
        let bottom = v(c) + (v(d) - v(c)) * fx;
        (top + (bottom - top) * fy) / 255.0
    })
}

fn pack(c: [f32; 3]) -> u32 {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u32);
    (r << 16) | (g << 8) | b
}

/// One box-blur pass, horizontal then vertical. Running sum, so cost does not grow with radius.
fn blur(img: &[u32], w: usize, h: usize, radius: usize) -> Vec<u32> {
    let pass = |src: &[u32], lines: usize, len: usize, line_step: usize, step: usize| {
        let mut out = src.to_vec();
        let r = radius as isize;
        for line in 0..lines {
            let at =
                |k: isize| src[line * line_step + k.clamp(0, len as isize - 1) as usize * step];
            let mut sum = [0u32; 3];
            for k in -r..=r {
                let p = at(k);
                for (n, s) in [16, 8, 0].into_iter().enumerate() {
                    sum[n] += (p >> s) & 0xff;
                }
            }
            let count = 2 * radius as u32 + 1;
            for i in 0..len as isize {
                out[line * line_step + i as usize * step] =
                    ((sum[0] / count) << 16) | ((sum[1] / count) << 8) | (sum[2] / count);
                let (old, new) = (at(i - r), at(i + r + 1));
                for (n, s) in [16, 8, 0].into_iter().enumerate() {
                    sum[n] = sum[n] + ((new >> s) & 0xff) - ((old >> s) & 0xff);
                }
            }
        }
        out
    };
    pass(&pass(img, h, w, w, 1), w, h, 1, w)
}

/// `background` is the wallpaper behind the tile plus `pad` extra pixels on every
/// side, so refraction can sample the surroundings. Returns the w*h tile.
pub fn render(background: &[u32], w: usize, h: usize, pad: usize, g: Glass) -> Vec<u32> {
    let (bw, bh) = (w + 2 * pad, h + 2 * pad);
    assert!(w > 0 && h > 0 && background.len() == bw * bh);
    let blurred = blur(&blur(background, bw, bh, g.blur_px), bw, bh, g.blur_px);
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let r = g.radius.min(hw).min(hh);
    let z = g.z_radius.max(1.0);
    let offset = pad as f32;

    let shade = |i: usize| -> u32 {
        let (px, py) = ((i % w) as f32, (i / w) as f32);
        let (x, y) = (px + 0.5 - hw, py + 0.5 - hh);
        let distance = sdf(x, y, hw, hh, r);
        let inside = (-distance).max(0.0);
        let height = |x, y| bevel(-sdf(x, y, hw, hh, r), z);
        let gx = (height(x + 2.0, y) - height(x - 2.0, y)) / 4.0;
        let gy = (height(x, y + 2.0) - height(x, y - 2.0)) / 4.0;
        let n = normalize([-gx, -gy, 1.0]);
        let edge = 1.0 - smoothstep(0.0, hw.min(hh) * 0.35, inside);
        let depth = smoothstep(0.0, z, inside);

        // Refraction: bend the sample position, pulling toward the centre
        let thick = bevel(inside, z) / z;
        let bend = (1.0 / 3.0) * (2.0 + thick * 0.5) * g.refraction * 30.0;
        let pull = g.refraction * 4.0 * depth;
        let sx = px + gx * bend - x / hw * pull;
        let sy = py + gy * bend - y / hh * pull;

        // Chromatic aberration: red and blue sample on opposite sides
        let ca = g.chroma * 36.0 * (edge * 0.7 + 0.3);
        let mix_at = |dir: f32| {
            let (x, y) = (sx + n[0] * ca * dir, sy + n[1] * ca * dir);
            let sharp = sample(background, bw, bh, x + offset, y + offset);
            let soft = sample(&blurred, bw, bh, x + offset, y + offset);
            let m = 1.0 - edge * 0.15;
            [0, 1, 2].map(|k| sharp[k] + (soft[k] - sharp[k]) * m)
        };
        let mut col = [mix_at(1.0)[0], mix_at(0.0)[1], mix_at(-1.0)[2]];

        col = col.map(|c| c * (1.0 + g.brightness));
        let lum = col[0] * 0.299 + col[1] * 0.587 + col[2] * 0.114;
        col = col.map(|c| lum + (c - lum) * (1.0 + g.saturation));
        let cool = [0.92, 0.95, 1.05];
        for k in 0..3 {
            col[k] *= 1.0 + (cool[k] - 1.0) * g.tint;
            col[k] *= 1.0 + 0.06 * depth;
        }

        // Lighting
        let fres = (1.0 - n[2].abs()).powi(4) * g.fresnel;
        let half = |l| {
            let l: [f32; 3] = normalize(l);
            normalize([l[0], l[1], l[2] + 1.0])
        };
        let spec = (dot(n, half([0.4, 0.7, 1.0])).max(0.0).powi(90)
            + dot(n, half([-0.3, -0.5, 1.0])).max(0.0).powi(50) * 0.3
            + dot(n, normalize([0.1, 0.3, 1.0])).max(0.0).powi(6) * 0.1
            + dot(n, half([0.0, 0.9, 0.4])).max(0.0).powi(120) * 0.6)
            * g.specular;
        let stroke = smoothstep(-2.5, -1.5, distance)
            * (1.0 - smoothstep(-1.0, 0.0, distance))
            * (0.4 + 0.6 * (0.5 - 0.5 * y / hh));
        let glow = edge * 0.22 + (1.0 - smoothstep(0.0, 5.0, inside)) * 0.15;
        let light =
            spec + (glow + stroke * 0.55) * g.edge_highlight + (n[1] * 0.5 + 0.5) * fres * 0.08;
        col = col.map(|c| c + light);
        col = col.map(|c| c + (1.0 - c) * fres * 0.2);

        pack(col)
    };

    // Share the rows between CPU cores so live dragging stays smooth.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let rows = h.div_ceil(cores);
    let mut out = vec![0; w * h];
    std::thread::scope(|scope| {
        for (band, chunk) in out.chunks_mut(rows * w).enumerate() {
            let shade = &shade;
            scope.spawn(move || {
                for (i, pixel) in chunk.iter_mut().enumerate() {
                    *pixel = shade(band * rows * w + i);
                }
            });
        }
    });
    out
}
