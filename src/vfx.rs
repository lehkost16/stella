use crate::assets::load_png_pixmap;
use crate::render::LogicalRect;
use serde::Deserialize;
use std::fs;
use std::path::Path;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

#[derive(Deserialize)]
struct VfxKf(usize, u8, u32, i32, u8, u32); // [tx, al, dur, tw, rm, rf]

#[derive(Deserialize)]
struct VfxSub(u8, usize, u32, Vec<VfxKf>); // [is_group, idx, start, kfs]

#[derive(Deserialize)]
struct VfxGroup {
    t: u32,
    s: Vec<VfxSub>,
}

#[derive(Deserialize)]
struct VfxData {
    total: u32,
    scale: f32,
    ox: f32,
    oy: f32,
    bounds: [f32; 4],
    imgs: Vec<[i32; 9]>, // [x, y, w, h, fx_off, fy_off, fw, fh, rot]
    tx: Vec<[f32; 6]>,
    curves: Vec<[f32; 4]>,
    groups: Vec<VfxGroup>,
}

pub struct VfxAsset {
    data: VfxData,
    parts: Vec<Option<Pixmap>>,
}

#[inline]
fn mat_mul(m1: [f32; 6], m2: [f32; 6]) -> [f32; 6] {
    let [a1, b1, c1, d1, x1, y1] = m1;
    let [a2, b2, c2, d2, x2, y2] = m2;
    [
        a1 * a2 + c1 * b2,
        b1 * a2 + d1 * b2,
        a1 * c2 + c1 * d2,
        b1 * c2 + d1 * d2,
        a1 * x2 + c1 * y2 + x1,
        b1 * x2 + d1 * y2 + y1,
    ]
}

#[inline]
fn lerp_mat(m0: [f32; 6], m1: [f32; 6], u: f32) -> [f32; 6] {
    [
        m0[0] + (m1[0] - m0[0]) * u,
        m0[1] + (m1[1] - m0[1]) * u,
        m0[2] + (m1[2] - m0[2]) * u,
        m0[3] + (m1[3] - m0[3]) * u,
        m0[4] + (m1[4] - m0[4]) * u,
        m0[5] + (m1[5] - m0[5]) * u,
    ]
}

fn cubic_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..10 {
        let mid = 0.5 * (lo + hi);
        let inv = 1.0 - mid;
        let bx = 3.0 * inv * inv * mid * x1 + 3.0 * inv * mid * mid * x2 + mid * mid * mid;
        if bx < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let u = 0.5 * (lo + hi);
    let inv = 1.0 - u;
    3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
}

fn crop_part(sheet: &Pixmap, spec: [i32; 9]) -> Option<Pixmap> {
    let [x, y, w, h, fx_off, fy_off, fw, fh, rot] = spec;
    if w <= 0 || h <= 0 || fw <= 0 || fh <= 0 {
        return None;
    }
    let sw = sheet.width() as i32;
    let sh = sheet.height() as i32;
    let x0 = x.clamp(0, sw);
    let y0 = y.clamp(0, sh);
    let x1 = (x + w).clamp(0, sw);
    let y1 = (y + h).clamp(0, sh);
    let cw = (x1 - x0) as usize;
    let ch = (y1 - y0) as usize;
    if cw == 0 || ch == 0 {
        return None;
    }

    let (uw, uh) = if rot != 0 { (ch, cw) } else { (cw, ch) };
    let out_w = (fw as usize).max(uw);
    let out_h = (fh as usize).max(uh);
    let mut dst = Pixmap::new(out_w as u32, out_h as u32)?;
    let sdata = sheet.data();
    let ddata = dst.data_mut();
    let sw_u = sw as usize;

    for r in 0..ch {
        for c in 0..cw {
            let si = (((y0 as usize) + r) * sw_u + (x0 as usize) + c) * 4;
            let (ux, uy) = if rot != 0 {
                // 90 deg CCW unrotation matches atlas packer orientation.
                (r as i32, (cw - 1 - c) as i32)
            } else {
                (c as i32, r as i32)
            };
            let dx = ux + fx_off;
            let dy = uy + fy_off;
            if dx >= 0 && dy >= 0 && (dx as usize) < out_w && (dy as usize) < out_h {
                let di = ((dy as usize) * out_w + (dx as usize)) * 4;
                ddata[di..di + 4].copy_from_slice(&sdata[si..si + 4]);
            }
        }
    }
    Some(dst)
}

impl VfxAsset {
    pub fn load(char_dir: &Path) -> Option<Self> {
        let json_raw = fs::read_to_string(char_dir.join("vfx.json")).ok()?;
        let data: VfxData = serde_json::from_str(&json_raw).ok()?;
        let sheet = load_png_pixmap(&char_dir.join("vfx.png"))?;
        let parts = data.imgs.iter().map(|&sp| crop_part(&sheet, sp)).collect();
        Some(Self { data, parts })
    }

    pub fn total_sec(&self) -> f32 {
        (self.data.total.max(1) as f32) / 60.0
    }

    pub fn world_bounds(&self, anchor_x: f32, anchor_y: f32) -> LogicalRect {
        let [bx0, by0, bx1, by1] = self.data.bounds;
        // Clamp extreme single-frame outliers so shm scratch canvas stays fast & crisp.
        let x0 = anchor_x + bx0.max(-280.0);
        let y0 = anchor_y + by0.max(-280.0);
        let x1 = anchor_x + bx1.min(280.0);
        let y1 = anchor_y + by1.min(240.0);
        LogicalRect {
            x: x0,
            y: y0,
            w: (x1 - x0).max(1.0),
            h: (y1 - y0).max(1.0),
        }
    }

    fn eval_group(
        &self,
        gi: usize,
        frame_f: f32,
        parent_mat: [f32; 6],
        parent_alpha: f32,
        draws: &mut Vec<(usize, [f32; 6], f32)>,
        depth: u8,
    ) {
        if depth > 14 {
            return;
        }
        let Some(g) = self.data.groups.get(gi) else {
            return;
        };
        for sp in &g.s {
            let local_t = frame_f - sp.2 as f32;
            if local_t < 0.0 || sp.3.is_empty() {
                continue;
            }
            let mut acc = 0.0f32;
            let mut chosen: Option<(usize, f32, u32)> = None;
            for (ki, kf) in sp.3.iter().enumerate() {
                let dur = kf.2.max(1);
                if local_t < acc + dur as f32 {
                    chosen = Some((ki, local_t - acc, dur));
                    break;
                }
                acc += dur as f32;
            }
            let Some((ki, sub_t, dur)) = chosen else {
                continue;
            };
            let kf0 = &sp.3[ki];
            let Some(&tx0) = self.data.tx.get(kf0.0) else {
                continue;
            };
            let al0 = kf0.1 as f32 / 255.0;
            let (tx, al) = if kf0.3 != 0 && ki + 1 < sp.3.len() && dur > 0 {
                let kf1 = &sp.3[ki + 1];
                let tx1 = self.data.tx.get(kf1.0).copied().unwrap_or(tx0);
                let al1 = kf1.1 as f32 / 255.0;
                let mut u = (sub_t / dur as f32).clamp(0.0, 1.0);
                if kf0.3 > 0 {
                    if let Some(&[x1, y1, x2, y2]) = self.data.curves.get((kf0.3 - 1) as usize) {
                        u = cubic_bezier(u, x1, y1, x2, y2);
                    }
                }
                (lerp_mat(tx0, tx1, u), al0 + (al1 - al0) * u)
            } else {
                (tx0, al0)
            };

            let eff_al = parent_alpha * al;
            if eff_al <= 0.01 {
                continue;
            }
            let world = mat_mul(parent_mat, tx);
            if sp.0 != 0 {
                let cg = sp.1;
                let ct = self
                    .data
                    .groups
                    .get(cg)
                    .map(|cg_g| cg_g.t.max(1))
                    .unwrap_or(1) as f32;
                let cf = match kf0.4 {
                    0 => kf0.5 as f32,
                    1 => (kf0.5 as f32 + sub_t) % ct,
                    _ => (kf0.5 as f32 + sub_t).min((ct - 1.0).max(0.0)),
                };
                self.eval_group(cg, cf, world, eff_al, draws, depth + 1);
            } else {
                draws.push((sp.1, world, eff_al));
            }
        }
    }

    pub fn render(
        &self,
        pm: &mut Pixmap,
        elapsed_sec: f32,
        anchor_x: f32,
        anchor_y: f32,
        xf: Transform,
    ) {
        if self.data.groups.is_empty() {
            return;
        }
        let max_f = self.data.total.saturating_sub(1) as f32;
        let frame_f = (elapsed_sec * 60.0).clamp(0.0, max_f);
        let root = [
            self.data.scale,
            0.0,
            0.0,
            self.data.scale,
            anchor_x + self.data.ox,
            anchor_y + self.data.oy,
        ];
        let mut draws = Vec::with_capacity(48);
        self.eval_group(0, frame_f, root, 1.0, &mut draws, 0);
        for (ii, [a, b, c, d, tx, ty], alpha) in draws {
            let Some(Some(part_pm)) = self.parts.get(ii) else {
                continue;
            };
            let m = xf.pre_concat(Transform::from_row(a, b, c, d, tx, ty));
            let paint = PixmapPaint {
                opacity: alpha.clamp(0.0, 1.0),
                quality: FilterQuality::Nearest,
                ..PixmapPaint::default()
            };
            pm.draw_pixmap(0, 0, part_pm.as_ref(), &paint, m, None);
        }
    }
}
