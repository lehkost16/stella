use crate::assets::{AssetStore, Element, Frame, SkillShape, THUMB_CELL, THUMB_COLS};
use crate::pet::{FxKind, MoveMode, Particle, PetEngine, PetPhase, SkillRing, SPRITE_SCALE};
use cosmic_text::{
    Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
    Wrap,
};
use std::collections::HashMap;
use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Rect, Stroke, Transform,
};

pub const DOCK_W: f32 = 249.0;
pub const DOCK_H: f32 = 28.0;

#[derive(Debug, Clone, Copy)]
pub struct PickerLayout {
    pub cols: usize,
    pub rows: usize,
    pub cell_w: f32,
    pub cell_h: f32,
    pub gap: f32,
    pub top_h: f32,
    pub side_w: f32,
    pub thumb_scale: f32,
    pub rect: LogicalRect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockBtn {
    Prev = 0,
    Char = 1,
    Next = 2,
    Skill = 3,
    Launch = 4,
    MoveMode = 5,
    AutoRotate = 6,
    Quit = 7,
}

pub const DOCK_BTN_COUNT: usize = 8;

pub const ALL_DOCK_BTNS: [DockBtn; DOCK_BTN_COUNT] = [
    DockBtn::Prev,
    DockBtn::Char,
    DockBtn::Next,
    DockBtn::Skill,
    DockBtn::Launch,
    DockBtn::MoveMode,
    DockBtn::AutoRotate,
    DockBtn::Quit,
];

#[derive(Debug, Clone, Copy)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn expanded(self, pad: f32) -> Self {
        Self {
            x: self.x - pad,
            y: self.y - pad,
            w: self.w + pad * 2.0,
            h: self.h + pad * 2.0,
        }
    }
}

#[derive(Default)]
pub struct UiState {
    pub hovered: bool,
    pub dock_alpha: f32,
    pub hovered_dock: Option<DockBtn>,
    pub picker_open: bool,
    pub picker_filter: i32, // -1 = all, -2 = fav, 0..5 = element
    pub picker_page: usize,
    pub picker_hover_cell: Option<usize>,
    pub picker_search: String,
}

impl UiState {
    pub fn new() -> Self {
        Self {
            picker_filter: -1,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy)]
struct Theme {
    bg: Color,
    card: Color,
    card_hover: Color,
    border: Color,
    fg: Color,
    muted: Color,
    accent: Color,
    shadow: Color,
}

fn make_theme(dark: bool) -> Theme {
    if dark {
        Theme {
            bg: Color::from_rgba8(42, 47, 58, 240),
            card: Color::from_rgba8(54, 60, 74, 232),
            card_hover: Color::from_rgba8(66, 74, 92, 244),
            border: Color::from_rgba8(76, 86, 106, 225),
            fg: Color::from_rgba8(236, 239, 244, 255),
            muted: Color::from_rgba8(156, 166, 184, 255),
            accent: Color::from_rgba8(136, 178, 242, 255),
            shadow: Color::from_rgba8(8, 11, 18, 66),
        }
    } else {
        Theme {
            bg: Color::from_rgba8(244, 246, 250, 242),
            card: Color::from_rgba8(235, 239, 246, 236),
            card_hover: Color::from_rgba8(223, 229, 240, 246),
            border: Color::from_rgba8(198, 207, 222, 225),
            fg: Color::from_rgba8(38, 44, 58, 255),
            muted: Color::from_rgba8(102, 114, 134, 255),
            accent: Color::from_rgba8(86, 128, 212, 255),
            shadow: Color::from_rgba8(14, 20, 34, 34),
        }
    }
}

fn elem_fx_color(elem: Element, dark_theme: bool) -> Color {
    if dark_theme {
        match elem {
            Element::Fire => Color::from_rgba8(248, 102, 76, 255),
            Element::Water => Color::from_rgba8(72, 182, 252, 255),
            Element::Thunder => Color::from_rgba8(252, 214, 62, 255),
            Element::Wind => Color::from_rgba8(82, 216, 138, 255),
            Element::Light => Color::from_rgba8(252, 232, 132, 255),
            Element::Dark => Color::from_rgba8(188, 124, 248, 255),
        }
    } else {
        // Deepen bright yellow/gold/mint slightly on Light matte desktops so pixel FX stay razor-sharp.
        match elem {
            Element::Fire => Color::from_rgba8(226, 74, 48, 255),
            Element::Water => Color::from_rgba8(34, 136, 224, 255),
            Element::Thunder => Color::from_rgba8(212, 148, 12, 255),
            Element::Wind => Color::from_rgba8(34, 166, 94, 255),
            Element::Light => Color::from_rgba8(206, 152, 22, 255),
            Element::Dark => Color::from_rgba8(136, 68, 208, 255),
        }
    }
}

fn elem_fx_accent(elem: Element, dark_theme: bool) -> Color {
    if dark_theme {
        match elem {
            Element::Fire => Color::from_rgba8(255, 212, 86, 255),
            Element::Water => Color::from_rgba8(168, 232, 255, 255),
            Element::Thunder => Color::from_rgba8(255, 246, 168, 255),
            Element::Wind => Color::from_rgba8(178, 248, 202, 255),
            Element::Light => Color::from_rgba8(255, 252, 214, 255),
            Element::Dark => Color::from_rgba8(224, 186, 255, 255),
        }
    } else {
        match elem {
            Element::Fire => Color::from_rgba8(232, 142, 24, 255),
            Element::Water => Color::from_rgba8(72, 174, 242, 255),
            Element::Thunder => Color::from_rgba8(236, 178, 28, 255),
            Element::Wind => Color::from_rgba8(74, 194, 126, 255),
            Element::Light => Color::from_rgba8(234, 184, 46, 255),
            Element::Dark => Color::from_rgba8(174, 110, 234, 255),
        }
    }
}

fn heal_fx_color(dark_theme: bool) -> Color {
    if dark_theme {
        Color::from_rgba8(108, 240, 168, 255)
    } else {
        Color::from_rgba8(28, 166, 94, 255)
    }
}

fn with_alpha(c: Color, mult: f32) -> Color {
    Color::from_rgba(c.red(), c.green(), c.blue(), (c.alpha() * mult).clamp(0.0, 1.0))
        .unwrap_or(c)
}

fn paint_solid(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.5522848;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    let kx = rx * 0.5522848;
    let ky = ry * 0.5522848;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - ry);
    pb.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    pb.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    pb.close();
    pb.finish()
}

fn fill_rrect(pm: &mut Pixmap, r: LogicalRect, rad: f32, c: Color, xf: Transform) {
    if let Some(path) = rounded_rect_path(r.x, r.y, r.w, r.h, rad) {
        pm.fill_path(&path, &paint_solid(c), FillRule::Winding, xf, None);
    }
}

fn stroke_rrect(pm: &mut Pixmap, r: LogicalRect, rad: f32, width: f32, c: Color, xf: Transform) {
    if let Some(path) = rounded_rect_path(r.x, r.y, r.w, r.h, rad) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint_solid(c), &stroke, xf, None);
    }
}

fn crop_sub_pixmap(src: &Pixmap, x: i32, y: i32, w: i32, h: i32) -> Option<Pixmap> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let x0 = x.clamp(0, sw);
    let y0 = y.clamp(0, sh);
    let x1 = (x + w).clamp(0, sw);
    let y1 = (y + h).clamp(0, sh);
    let cw = (x1 - x0) as u32;
    let ch = (y1 - y0) as u32;
    if cw == 0 || ch == 0 {
        return None;
    }
    let mut sub = Pixmap::new(cw, ch)?;
    let sdata = src.data();
    let ddata = sub.data_mut();
    let row_bytes = (cw as usize) * 4;
    for row in 0..ch as usize {
        let s_off = (((y0 as usize) + row) * (sw as usize) + (x0 as usize)) * 4;
        let d_off = row * row_bytes;
        ddata[d_off..d_off + row_bytes].copy_from_slice(&sdata[s_off..s_off + row_bytes]);
    }
    Some(sub)
}

/// Un-rotate a 90 deg CW atlas crop into upright orientation before pixel-art HD upscaling.
fn unrotate_ccw_90(src: &Pixmap) -> Option<Pixmap> {
    let sw = src.width() as usize;
    let sh = src.height() as usize;
    let mut dst = Pixmap::new(sh as u32, sw as u32)?;
    let s = src.data();
    let d = dst.data_mut();
    for r in 0..sh {
        for c in 0..sw {
            let si = (r * sw + c) * 4;
            let dr = sw - 1 - c;
            let dc = r;
            let di = (dr * sh + dc) * 4;
            d[di..di + 4].copy_from_slice(&s[si..si + 4]);
        }
    }
    Some(dst)
}

fn draw_pixel_bitmap(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    px: f32,
    rows: &[&str],
    col: Color,
    xf: Transform,
) {
    let nr = rows.len() as f32;
    let nc = rows.first().map(|r| r.len()).unwrap_or(0) as f32;
    let ox = (cx - nc * px * 0.5).round();
    let oy = (cy - nr * px * 0.5).round();
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = false;
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            if ch == b'#' {
                if let Some(rect) = Rect::from_xywh(ox + x as f32 * px, oy + y as f32 * px, px, px)
                {
                    pm.fill_rect(rect, &paint, xf, None);
                }
            }
        }
    }
}

const FX_SHARD: [&str; 3] = [".#.", "###", ".#."];
const FX_SPARK: [&str; 5] = ["..#..", "..#..", "#####", "..#..", "..#.."];
const FX_STAR: [&str; 5] = ["..#..", ".###.", "#####", ".#.#.", "#...#"];
const FX_ORB: [&str; 5] = [".###.", "#####", "#####", "#####", ".###."];
const FX_FIRE: [&str; 5] = ["..#..", "..##.", ".###.", "####.", ".##.."];
const FX_WATER: [&str; 5] = ["..#..", "..#..", ".###.", "#####", ".###."];
const FX_THUNDER: [&str; 5] = ["..##.", ".##..", "#####", "..##.", ".##.."];
const FX_WIND: [&str; 5] = ["...##", "..###", ".###.", "##...", "#...."];
const FX_LIGHT: [&str; 7] = [
    "...#...", "...#...", "..###..", "#######", "..###..", "...#...", "...#...",
];
const FX_DARK: [&str; 5] = ["..###", ".##..", "##...", ".##..", "..###"];
const FX_HEAL_PLUS: [&str; 6] = ["..##..", "..##..", "######", "######", "..##..", "..##.."];
const FX_BUFF_ARROW: [&str; 5] = ["..#..", ".###.", "#.#.#", "..#..", "..#.."];
const FX_SLEEP_Z: [&str; 5] = ["#####", "...#.", "..#..", ".#...", "#####"];
const FX_HEART: [&str; 6] = [
    ".##.##.", "#######", "#######", ".#####.", "..###..", "...#...",
];
const FX_MUSIC: [&str; 6] = ["..###.", "..#.##", "..#...", ".###..", "####..", ".##..."];
const FX_QUESTION: [&str; 7] = [
    ".###.", "#...#", "...#.", "..#..", "..#..", ".....", "..#..",
];
const FX_EXCLAIM: [&str; 7] = [".#.", "###", "###", ".#.", ".#.", "...", ".#."];

fn elem_glyph_rows(elem: Element) -> (&'static [&'static str], f32) {
    match elem {
        Element::Fire => (&FX_FIRE, 2.0),
        Element::Water => (&FX_WATER, 2.0),
        Element::Thunder => (&FX_THUNDER, 2.0),
        Element::Wind => (&FX_WIND, 2.0),
        Element::Light => (&FX_LIGHT, 1.5),
        Element::Dark => (&FX_DARK, 2.0),
    }
}

fn draw_pixel_particle(pm: &mut Pixmap, pt: &Particle, dark_theme: bool, xf: Transform) {
    let t = pt.life / pt.max_life.max(0.01);
    let al = if t < 0.3 { t / 0.3 } else { 1.0 };
    let base = match pt.kind {
        FxKind::HealPlus => heal_fx_color(dark_theme),
        FxKind::SleepZ => {
            if dark_theme {
                Color::from_rgba8(136, 198, 255, 255)
            } else {
                Color::from_rgba8(56, 118, 212, 255)
            }
        }
        FxKind::Heart => {
            if dark_theme {
                Color::from_rgba8(255, 116, 156, 255)
            } else {
                Color::from_rgba8(230, 62, 108, 255)
            }
        }
        FxKind::MusicNote => {
            if dark_theme {
                Color::from_rgba8(122, 232, 204, 255)
            } else {
                Color::from_rgba8(30, 156, 132, 255)
            }
        }
        FxKind::Question => {
            if dark_theme {
                Color::from_rgba8(255, 216, 86, 255)
            } else {
                Color::from_rgba8(212, 144, 16, 255)
            }
        }
        FxKind::Exclaim => {
            if dark_theme {
                Color::from_rgba8(255, 126, 86, 255)
            } else {
                Color::from_rgba8(228, 72, 38, 255)
            }
        }
        _ if pt.accent => elem_fx_accent(pt.elem, dark_theme),
        _ => elem_fx_color(pt.elem, dark_theme),
    };
    let col = with_alpha(base, al);
    let rows: &[&str] = match pt.kind {
        FxKind::Star => &FX_STAR,
        FxKind::Orb => &FX_ORB,
        FxKind::Spark => &FX_SPARK,
        FxKind::FireEmber => &FX_FIRE,
        FxKind::WaterDrop => &FX_WATER,
        FxKind::ThunderBolt => &FX_THUNDER,
        FxKind::WindLeaf => &FX_WIND,
        FxKind::LightCross => &FX_LIGHT,
        FxKind::DarkMoon => &FX_DARK,
        FxKind::HealPlus => &FX_HEAL_PLUS,
        FxKind::BuffArrow => &FX_BUFF_ARROW,
        FxKind::SleepZ => &FX_SLEEP_Z,
        FxKind::Heart => &FX_HEART,
        FxKind::MusicNote => &FX_MUSIC,
        FxKind::Question => &FX_QUESTION,
        FxKind::Exclaim => &FX_EXCLAIM,
    };
    draw_pixel_bitmap(pm, pt.x, pt.y, pt.px, rows, col, xf);
}

fn jagged_arc_path(cx: f32, cy: f32, rad: f32, a0: f32, a1: f32, segs: usize) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for i in 0..=segs {
        let a = a0 + (a1 - a0) * (i as f32 / segs as f32);
        let r = if i == 0 || i == segs {
            rad
        } else if i % 2 == 1 {
            rad * 1.10
        } else {
            rad * 0.90
        };
        let px = cx + a.cos() * r;
        let py = cy + a.sin() * r;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.finish()
}

fn corner_brackets_path(cx: f32, cy: f32, r: f32, arm: f32, rot: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for k in 0..4 {
        let a = rot + (k as f32) * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let (ca, sa) = (a.cos(), a.sin());
        let (tx, ty) = (-sa, ca);
        let vx = cx + ca * r;
        let vy = cy + sa * r;
        // Two perpendicular legs bending cleanly inward from each corner vertex.
        let l1x = vx + (-ca + tx) * (arm * 0.707);
        let l1y = vy + (-sa + ty) * (arm * 0.707);
        let l2x = vx + (-ca - tx) * (arm * 0.707);
        let l2y = vy + (-sa - ty) * (arm * 0.707);
        pb.move_to(l1x, l1y);
        pb.line_to(vx, vy);
        pb.line_to(l2x, l2y);
    }
    pb.finish()
}

fn jagged_ring_path(cx: f32, cy: f32, rad: f32, spikes: usize, phase: f32) -> Option<Path> {
    let n = spikes * 2;
    let mut pb = PathBuilder::new();
    for i in 0..n {
        let ang = (i as f32) * (std::f32::consts::TAU / n as f32) + phase;
        let r = if i % 2 == 0 { rad * 1.11 } else { rad * 0.89 };
        let px = cx + ang.cos() * r;
        let py = cy + ang.sin() * r;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.close();
    pb.finish()
}

fn arc_path(cx: f32, cy: f32, rad: f32, a0: f32, a1: f32, steps: usize) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
        let px = cx + a.cos() * rad;
        let py = cy + a.sin() * rad;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.finish()
}

fn rotated_square_path(cx: f32, cy: f32, rad: f32, rot: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for i in 0..4 {
        let a = rot + (i as f32) * std::f32::consts::FRAC_PI_2;
        let px = cx + a.cos() * rad;
        let py = cy + a.sin() * rad;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.close();
    pb.finish()
}

fn draw_skill_ring(pm: &mut Pixmap, rg: &SkillRing, dark_theme: bool, xf: Transform) {
    let p = (rg.t / rg.max_t.max(0.01)).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - p) * (1.0 - p);
    let rad = rg.start_r + (rg.max_r - rg.start_r) * ease;
    let al = if p < 0.25 {
        1.0
    } else {
        ((1.0 - p) / 0.75).powf(0.9)
    };
    let col = if rg.layer == 0 {
        elem_fx_color(rg.elem, dark_theme)
    } else {
        elem_fx_accent(rg.elem, dark_theme)
    };
    let stroke_col = with_alpha(col, al * 0.94);
    let glyph_col = with_alpha(col, al);
    let (eglyph, epx) = elem_glyph_rows(rg.elem);

    match rg.shape {
        SkillShape::Front => {
            let dir = if rg.facing_left { -1.0 } else { 1.0 };
            let base_a = if rg.facing_left { std::f32::consts::PI } else { 0.0 };
            let cx = rg.x + dir * (4.0 + ease * 10.0);
            let span = if rg.layer == 0 { 0.96 } else { 0.74 };
            let arc = if rg.elem == Element::Thunder {
                jagged_arc_path(cx, rg.y, rad, base_a - span, base_a + span, 8)
            } else {
                arc_path(cx, rg.y, rad, base_a - span, base_a + span, 16)
            };
            if let Some(ap) = arc {
                let st = Stroke {
                    width: if rg.layer == 0 { 2.6 * (1.0 - p * 0.35) } else { 1.65 },
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Bevel,
                    ..Stroke::default()
                };
                pm.stroke_path(&ap, &paint_solid(stroke_col), &st, xf, None);
            }
            if rg.layer == 0 {
                for off in [-0.62f32, 0.0, 0.62] {
                    let a = base_a + off;
                    let sx = cx + a.cos() * (rad + 4.0);
                    let sy = rg.y + a.sin() * (rad + 4.0);
                    draw_pixel_bitmap(pm, sx, sy, epx, eglyph, glyph_col, xf);
                }
            } else {
                // Crisp forward impact tip pip
                let sx = cx + base_a.cos() * (rad + 5.0);
                let sy = rg.y + base_a.sin() * (rad + 5.0);
                draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_SHARD, glyph_col, xf);
            }
            return;
        }
        SkillShape::Target => {
            if rg.layer == 0 {
                // Contracting 4-corner lock-on reticle + cardinal crosshair ticks
                let rot = (1.0 - ease) * 0.28;
                let arm = (rad * 0.34).clamp(9.0, 16.0);
                if let Some(bp) = corner_brackets_path(rg.x, rg.y, rad, arm, rot) {
                    let st = Stroke {
                        width: 2.1,
                        line_cap: LineCap::Square,
                        line_join: LineJoin::Miter,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&bp, &paint_solid(stroke_col), &st, xf, None);
                }
                let mut tb = PathBuilder::new();
                for k in 0..4 {
                    let a = rot + (k as f32) * std::f32::consts::FRAC_PI_2;
                    let (ca, sa) = (a.cos(), a.sin());
                    tb.move_to(rg.x + ca * (rad * 0.72), rg.y + sa * (rad * 0.72));
                    tb.line_to(rg.x + ca * (rad * 0.94), rg.y + sa * (rad * 0.94));
                }
                if let Some(tp) = tb.finish() {
                    let st = Stroke {
                        width: 1.6,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(
                        &tp,
                        &paint_solid(with_alpha(elem_fx_accent(rg.elem, dark_theme), al * 0.9)),
                        &st,
                        xf,
                        None,
                    );
                }
            } else {
                // Lock-confirmed diamond flash + 4 corner elemental glyphs
                if let Some(dp) = rotated_square_path(rg.x, rg.y, rad, 0.0) {
                    let st = Stroke {
                        width: 1.95 * (1.0 - p * 0.3),
                        line_join: LineJoin::Miter,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&dp, &paint_solid(stroke_col), &st, xf, None);
                }
                for k in 0..4 {
                    let a = (k as f32) * std::f32::consts::FRAC_PI_2;
                    let sx = rg.x + a.cos() * (rad + 4.0);
                    let sy = rg.y + a.sin() * (rad + 4.0);
                    draw_pixel_bitmap(pm, sx, sy, epx, eglyph, glyph_col, xf);
                }
            }
            return;
        }
        SkillShape::Heal => {
            let heal_col = heal_fx_color(dark_theme);
            if rg.layer == 0 {
                let cy = rg.y + 16.0 - ease * 36.0;
                let ry = rad * 0.44;
                if let Some(ep) = ellipse_path(rg.x, cy, rad, ry) {
                    let st = Stroke {
                        width: 2.0 * (1.0 - p * 0.35),
                        ..Stroke::default()
                    };
                    pm.stroke_path(&ep, &paint_solid(stroke_col), &st, xf, None);
                }
                let rot = p * 0.75;
                for k in 0..4 {
                    let a = (k as f32) * std::f32::consts::FRAC_PI_2 + rot;
                    let sx = rg.x + a.cos() * rad;
                    let sy = cy + a.sin() * ry;
                    draw_pixel_bitmap(pm, sx, sy, 1.5, &FX_HEAL_PLUS, with_alpha(heal_col, al), xf);
                }
            } else {
                let cy = rg.y - ease * 10.0;
                if let Some(ep) = ellipse_path(rg.x, cy, rad, rad) {
                    let st = Stroke {
                        width: 1.5,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&ep, &paint_solid(with_alpha(heal_col, al * 0.85)), &st, xf, None);
                }
                let rot = -p * 0.5;
                for k in 0..3 {
                    let a = (k as f32) * (std::f32::consts::TAU / 3.0) + rot;
                    let sx = rg.x + a.cos() * (rad + 3.0);
                    let sy = cy + a.sin() * (rad + 3.0);
                    draw_pixel_bitmap(pm, sx, sy, epx, eglyph, glyph_col, xf);
                }
            }
            return;
        }
        SkillShape::Orbit => {
            let ry = rad * 0.66;
            if let Some(ep) = ellipse_path(rg.x, rg.y, rad, ry) {
                let st = Stroke {
                    width: if rg.layer == 0 { 1.35 } else { 1.1 },
                    ..Stroke::default()
                };
                pm.stroke_path(&ep, &paint_solid(with_alpha(col, al * 0.65)), &st, xf, None);
            }
            if rg.layer == 0 {
                // 3 crisp pixel satellite multiballs with bright elemental core
                let core_col = with_alpha(elem_fx_accent(rg.elem, dark_theme), al);
                let rot = p * std::f32::consts::TAU * 1.15;
                for k in 0..3 {
                    let a = (k as f32) * (std::f32::consts::TAU / 3.0) + rot;
                    let sx = rg.x + a.cos() * rad;
                    let sy = rg.y + a.sin() * ry;
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_ORB, glyph_col, xf);
                    draw_pixel_bitmap(pm, sx, sy, 1.5, &FX_SHARD, core_col, xf);
                }
            } else {
                let rot = -p * std::f32::consts::TAU * 0.85 + 0.5;
                for k in 0..3 {
                    let a = (k as f32) * (std::f32::consts::TAU / 3.0) + rot;
                    let sx = rg.x + a.cos() * rad;
                    let sy = rg.y + a.sin() * ry;
                    draw_pixel_bitmap(pm, sx, sy, epx, eglyph, glyph_col, xf);
                }
            }
            return;
        }
        SkillShape::Buff => {
            let cy = rg.y + (if rg.layer == 0 { 22.0 } else { 18.0 }) - ease * (if rg.layer == 0 { 58.0 } else { 48.0 });
            let ry = rad * 0.34;
            if let Some(ep) = ellipse_path(rg.x, cy, rad, ry) {
                let st = Stroke {
                    width: if rg.layer == 0 { 2.1 * (1.0 - p * 0.3) } else { 1.5 },
                    ..Stroke::default()
                };
                pm.stroke_path(&ep, &paint_solid(stroke_col), &st, xf, None);
            }
            if rg.layer == 0 {
                for a in [-1.05f32, -2.09, 0.55, 2.59] {
                    let sx = rg.x + a.cos() * rad;
                    let sy = cy + a.sin() * ry - 4.0;
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_BUFF_ARROW, glyph_col, xf);
                }
            } else {
                for k in 0..4 {
                    let a = (k as f32) * std::f32::consts::FRAC_PI_2 + p * 0.6;
                    let sx = rg.x + a.cos() * rad;
                    let sy = cy + a.sin() * ry;
                    draw_pixel_bitmap(pm, sx, sy, epx, eglyph, glyph_col, xf);
                }
            }
            return;
        }
        SkillShape::Burst => {}
    }

    match rg.elem {
        Element::Fire => {
            if let Some(ep) = ellipse_path(rg.x, rg.y, rad, rad) {
                let st = Stroke {
                    width: if rg.layer == 0 { 2.2 * (1.0 - p * 0.4) } else { 1.5 },
                    ..Stroke::default()
                };
                pm.stroke_path(&ep, &paint_solid(stroke_col), &st, xf, None);
            }
            if rg.layer == 0 {
                let rot = p * 0.55;
                for k in 0..6 {
                    let ang = (k as f32) * (std::f32::consts::TAU / 6.0) + rot;
                    let sx = rg.x + ang.cos() * (rad + 3.0);
                    let sy = rg.y + ang.sin() * (rad + 3.0);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_FIRE, glyph_col, xf);
                }
            } else {
                let rot = -p * 0.6;
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4 + rot;
                    let sx = rg.x + ang.cos() * (rad + 2.0);
                    let sy = rg.y + ang.sin() * (rad + 2.0);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_SHARD, glyph_col, xf);
                }
            }
        }
        Element::Water => {
            if let Some(ep) = ellipse_path(rg.x, rg.y, rad, rad) {
                let st = Stroke {
                    width: if rg.layer == 0 { 2.0 * (1.0 - p * 0.45) } else { 1.5 * (1.0 - p * 0.3) },
                    ..Stroke::default()
                };
                pm.stroke_path(&ep, &paint_solid(stroke_col), &st, xf, None);
            }
            if rg.layer == 0 {
                let rot = p * 0.35;
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4 + rot;
                    let sx = rg.x + ang.cos() * (rad + 3.5);
                    let sy = rg.y + ang.sin() * (rad + 3.5);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_WATER, glyph_col, xf);
                }
            }
        }
        Element::Thunder => {
            let spikes = if rg.layer == 0 { 6 } else { 4 };
            // Stepped phase jitter makes the electric polygon visibly crackle without blurry glow.
            let phase = (p * 6.0).floor() * 0.28 + if rg.layer == 0 { 0.0 } else { 0.4 };
            if let Some(jp) = jagged_ring_path(rg.x, rg.y, rad, spikes, phase) {
                let st = Stroke {
                    width: if rg.layer == 0 { 2.3 * (1.0 - p * 0.3) } else { 1.65 },
                    line_join: LineJoin::Bevel,
                    ..Stroke::default()
                };
                pm.stroke_path(&jp, &paint_solid(stroke_col), &st, xf, None);
            }
            if rg.layer == 0 {
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + phase;
                    let sx = rg.x + ang.cos() * (rad * 1.08 + 3.0);
                    let sy = rg.y + ang.sin() * (rad * 1.08 + 3.0);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_THUNDER, glyph_col, xf);
                }
            }
        }
        Element::Wind => {
            let (span, rot, width) = if rg.layer == 0 {
                (115.0f32.to_radians(), p * 1.9, 2.2 * (1.0 - p * 0.4))
            } else {
                (85.0f32.to_radians(), std::f32::consts::FRAC_PI_2 + p * 2.4, 1.45)
            };
            let st = Stroke {
                width,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            for k in 0..2 {
                let a0 = rot + (k as f32) * std::f32::consts::PI;
                let a1 = a0 + span;
                if let Some(ap) = arc_path(rg.x, rg.y, rad, a0, a1, 14) {
                    pm.stroke_path(&ap, &paint_solid(stroke_col), &st, xf, None);
                }
                if rg.layer == 0 {
                    let lx = rg.x + a1.cos() * (rad + 3.0);
                    let ly = rg.y + a1.sin() * (rad + 3.0);
                    draw_pixel_bitmap(pm, lx, ly, 2.0, &FX_WIND, glyph_col, xf);
                }
            }
        }
        Element::Light => {
            if let Some(ep) = ellipse_path(rg.x, rg.y, rad, rad) {
                let st = Stroke {
                    width: if rg.layer == 0 { 1.9 * (1.0 - p * 0.35) } else { 1.4 },
                    ..Stroke::default()
                };
                pm.stroke_path(&ep, &paint_solid(stroke_col), &st, xf, None);
            }
            if rg.layer == 0 {
                let mut rb = PathBuilder::new();
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2;
                    let (ca, sa) = (ang.cos(), ang.sin());
                    rb.move_to(rg.x + ca * (rad - 4.0).max(4.0), rg.y + sa * (rad - 4.0).max(4.0));
                    rb.line_to(rg.x + ca * (rad + 10.0), rg.y + sa * (rad + 10.0));
                }
                if let Some(rp) = rb.finish() {
                    let st = Stroke {
                        width: 1.8 * (1.0 - p * 0.3),
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&rp, &paint_solid(stroke_col), &st, xf, None);
                }
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                    let sx = rg.x + ang.cos() * (rad + 4.0);
                    let sy = rg.y + ang.sin() * (rad + 4.0);
                    draw_pixel_bitmap(pm, sx, sy, 1.5, &FX_LIGHT, glyph_col, xf);
                }
            } else {
                let rot = p * 0.6;
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + rot;
                    let sx = rg.x + ang.cos() * (rad + 2.5);
                    let sy = rg.y + ang.sin() * (rad + 2.5);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_SHARD, glyph_col, xf);
                }
            }
        }
        Element::Dark => {
            if rg.layer == 0 {
                let st = Stroke {
                    width: 1.9 * (1.0 - p * 0.3),
                    line_join: LineJoin::Miter,
                    ..Stroke::default()
                };
                if let Some(sq1) = rotated_square_path(rg.x, rg.y, rad, p * 0.65) {
                    pm.stroke_path(&sq1, &paint_solid(stroke_col), &st, xf, None);
                }
                if let Some(sq2) = rotated_square_path(
                    rg.x,
                    rg.y,
                    rad,
                    std::f32::consts::FRAC_PI_4 - p * 0.65,
                ) {
                    pm.stroke_path(
                        &sq2,
                        &paint_solid(with_alpha(elem_fx_accent(rg.elem, dark_theme), al * 0.85)),
                        &st,
                        xf,
                        None,
                    );
                }
                let rot = p * 0.45;
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + rot;
                    let sx = rg.x + ang.cos() * (rad + 4.5);
                    let sy = rg.y + ang.sin() * (rad + 4.5);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_DARK, glyph_col, xf);
                }
            } else {
                if let Some(ep) = ellipse_path(rg.x, rg.y, rad, rad) {
                    let st = Stroke {
                        width: 1.4,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&ep, &paint_solid(stroke_col), &st, xf, None);
                }
                let rot = -p * 0.8;
                for k in 0..4 {
                    let ang = (k as f32) * std::f32::consts::FRAC_PI_2 + rot;
                    let sx = rg.x + ang.cos() * (rad + 2.5);
                    let sy = rg.y + ang.sin() * (rad + 2.5);
                    draw_pixel_bitmap(pm, sx, sy, 2.0, &FX_SHARD, glyph_col, xf);
                }
            }
        }
    }
}

fn skill_ready_draw_scale(f: &Frame, base_scale: f32, stage_h: f32, cy_inout: &mut f32) -> f32 {
    let fw = if f.rot { f.h } else { f.w } as f32;
    let fh = if f.rot { f.w } else { f.h } as f32;
    let max_dim = fw.max(fh);
    // Keep standard skill_ready sprites at native 3x; gently cap oversized blast frames (>96px raw).
    let mut sc = base_scale;
    if max_dim > 96.0 {
        let cap = if stage_h >= 500.0 {
            268.0
        } else {
            (stage_h * 0.68).min(192.0)
        };
        sc = base_scale.min(cap / max_dim);
    }
    let bottom = *cy_inout + (f.oy as f32 + fh) * sc;
    if bottom > stage_h - 14.0 {
        *cy_inout -= bottom - (stage_h - 14.0);
    }
    let top = *cy_inout + f.oy as f32 * sc;
    if top < 24.0 {
        *cy_inout += 24.0 - top;
    }
    sc
}

fn special_draw_scale(f: &Frame, base_scale: f32, stage_h: f32, cy_inout: &mut f32) -> f32 {
    let fw = if f.rot { f.h } else { f.w } as f32;
    let fh = if f.rot { f.w } else { f.h } as f32;
    let max_dim = fw.max(fh);
    let mut sc = base_scale;
    if max_dim > 54.0 {
        // Keep compact preview boxes tidy while letting full desktop specials shine generously.
        let cap = if stage_h >= 500.0 {
            (stage_h * 0.42).min(300.0)
        } else {
            (stage_h * 0.48).min(188.0)
        };
        sc = base_scale.min(cap / max_dim);
    }
    let bottom = *cy_inout + (f.oy as f32 + fh) * sc;
    if bottom > stage_h - 24.0 {
        *cy_inout -= bottom - (stage_h - 24.0);
    }
    let top = *cy_inout + f.oy as f32 * sc;
    if top < 44.0 {
        *cy_inout += 44.0 - top;
    }
    sc
}

#[derive(Hash, PartialEq, Eq)]
struct TextKey {
    text: String,
    font_px_10: u32,
    bold: bool,
    max_w_px: u32,
}

struct CachedText {
    buf: Buffer,
    w_px: f32,
    h_px: f32,
}

#[derive(PartialEq, Eq)]
struct FrameCacheKey {
    char_idx: usize,
    sheet: u8,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    rot: bool,
}

pub struct Renderer {
    font_sys: FontSystem,
    swash: SwashCache,
    text_cache: HashMap<TextKey, CachedText>,
    frame_cache: Option<(FrameCacheKey, Pixmap)>,
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            font_sys: FontSystem::new(),
            swash: SwashCache::new(),
            text_cache: HashMap::new(),
            frame_cache: None,
        }
    }

    fn get_or_shape_text(
        &mut self,
        text: &str,
        font_px: f32,
        line_h: f32,
        bold: bool,
        max_w: Option<f32>,
    ) -> (f32, f32, TextKey) {
        let key = TextKey {
            text: text.to_string(),
            font_px_10: (font_px * 10.0).round() as u32,
            bold,
            max_w_px: max_w.map(|v| v.round() as u32).unwrap_or(0),
        };
        if let Some(hit) = self.text_cache.get(&key) {
            return (hit.w_px, hit.h_px, key);
        }
        if self.text_cache.len() >= 48 {
            self.text_cache.clear();
        }
        let mut buf = Buffer::new(&mut self.font_sys, Metrics::new(font_px, line_h));
        buf.set_wrap(
            &mut self.font_sys,
            if max_w.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buf.set_size(&mut self.font_sys, max_w, None);
        let attrs = Attrs::new()
            .family(Family::SansSerif)
            .weight(if bold { Weight::BOLD } else { Weight::NORMAL });
        buf.set_text(&mut self.font_sys, text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.font_sys, false);

        let mut w = 0.0f32;
        let mut lines = 0usize;
        for run in buf.layout_runs() {
            w = w.max(run.line_w);
            lines += 1;
        }
        let h = (lines.max(1) as f32) * line_h;
        self.text_cache.insert(
            TextKey {
                text: key.text.clone(),
                font_px_10: key.font_px_10,
                bold: key.bold,
                max_w_px: key.max_w_px,
            },
            CachedText {
                buf,
                w_px: w,
                h_px: h,
            },
        );
        (w, h, key)
    }

    fn draw_cached_text(
        &mut self,
        pm: &mut Pixmap,
        key: &TextKey,
        ox: f32,
        oy: f32,
        col: Color,
        dpr: f32,
        clip_x_max: Option<f32>,
    ) {
        let Some(entry) = self.text_cache.get(key) else {
            return;
        };
        let pm_w = pm.width() as i32;
        let pm_h = pm.height() as i32;
        let data = pm.data_mut();
        let src_r = col.red();
        let src_g = col.green();
        let src_b = col.blue();
        let src_a = col.alpha();
        let max_px_x = clip_x_max.map(|x| (x * dpr).round() as i32).unwrap_or(pm_w);

        entry.buf.draw(
            &mut self.font_sys,
            &mut self.swash,
            TextColor::rgba(255, 255, 255, 255),
            |gx, gy, _w, _h, tc| {
                let a = tc.a();
                if a == 0 {
                    return;
                }
                let px = (ox * dpr).round() as i32 + gx;
                let py = (oy * dpr).round() as i32 + gy;
                if px < 0 || py < 0 || px >= pm_w || py >= pm_h || px >= max_px_x {
                    return;
                }
                let eff_a = (a as f32 / 255.0) * src_a;
                if eff_a <= 0.001 {
                    return;
                }
                let idx = ((py as usize) * (pm_w as usize) + (px as usize)) * 4;
                let inv = 1.0 - eff_a;
                let dr = data[idx] as f32 / 255.0;
                let dg = data[idx + 1] as f32 / 255.0;
                let db = data[idx + 2] as f32 / 255.0;
                let da = data[idx + 3] as f32 / 255.0;
                data[idx] = ((src_r * eff_a + dr * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 1] = ((src_g * eff_a + dg * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 2] = ((src_b * eff_a + db * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 3] = ((eff_a + da * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            },
        );
    }

    fn draw_text_centered(
        &mut self,
        pm: &mut Pixmap,
        text: &str,
        r: LogicalRect,
        pt: f32,
        bold: bool,
        col: Color,
        dpr: f32,
        tx: f32,
        ty: f32,
    ) {
        let font_px = pt * dpr;
        let line_h = (pt * 1.32) * dpr;
        let (tw_px, th_px, key) = self.get_or_shape_text(text, font_px, line_h, bold, None);
        let tw = tw_px / dpr;
        let th = th_px / dpr;
        let x = tx + r.x + (r.w - tw) * 0.5;
        let y = ty + r.y + (r.h - th) * 0.5;
        self.draw_cached_text(pm, &key, x, y, col, dpr, Some(tx + r.x + r.w - 2.0));
    }

    fn draw_pixel_sprite_frame(
        &mut self,
        dst: &mut Pixmap,
        char_idx: usize,
        std_pm: &Pixmap,
        sp_pm: Option<&Pixmap>,
        f: &Frame,
        cx: f32,
        cy: f32,
        sx: f32,
        sy: f32,
        flip_x: bool,
        rot_deg: f32,
        dpr: f32,
        offset: (f32, f32),
    ) {
        let src = if f.sheet == 1 {
            sp_pm.unwrap_or(std_pm)
        } else {
            std_pm
        };
        // Snap unscaled sprites to exact integer physical pixels so 1.25x fractional scaling stays crisp.
        let is_downscaled = sx < SPRITE_SCALE - 0.05;
        let (phys_sx, phys_sy) = if is_downscaled {
            (sx * dpr, sy * dpr)
        } else {
            let k_base = (sx * dpr).round().max(1.0);
            let ratio = if sx > 0.01 { sy / sx } else { 1.0 };
            (k_base, (k_base * ratio).max(1.0))
        };

        let key = FrameCacheKey {
            char_idx,
            sheet: f.sheet,
            x: f.x,
            y: f.y,
            w: f.w,
            h: f.h,
            rot: f.rot,
        };
        let cache_hit = self.frame_cache.as_ref().map(|(k, _)| k == &key).unwrap_or(false);
        if !cache_hit {
            let Some(crop) = crop_sub_pixmap(src, f.x, f.y, f.w, f.h) else {
                return;
            };
            let upright = if f.rot {
                match unrotate_ccw_90(&crop) {
                    Some(u) => u,
                    None => return,
                }
            } else {
                crop
            };
            self.frame_cache = Some((key, upright));
        }

        let Some((_, raw_pm)) = &self.frame_cache else {
            return;
        };
        let px_cx = ((cx + offset.0) * dpr).round();
        let px_cy = ((cy + offset.1) * dpr).round();
        let xf = Transform::from_translate(px_cx, px_cy)
            .pre_rotate(rot_deg)
            .pre_scale(if flip_x { -phys_sx } else { phys_sx }, phys_sy)
            .pre_translate(f.ox as f32, f.oy as f32);

        let paint = PixmapPaint {
            quality: FilterQuality::Nearest,
            ..PixmapPaint::default()
        };
        dst.draw_pixmap(0, 0, raw_pm.as_ref(), &paint, xf, None);
    }

    /* --- Shared Layout Rects --- */

    pub fn dock_bar_rect(g: &PetEngine) -> LogicalRect {
        let bx = (g.unit.x - DOCK_W * 0.5).clamp(10.0, (g.stage_w - DOCK_W - 10.0).max(10.0));
        let by = (g.shadow_y() + 10.0).clamp(10.0, (g.stage_h - DOCK_H - 24.0).max(10.0));
        LogicalRect {
            x: bx,
            y: by,
            w: DOCK_W,
            h: DOCK_H,
        }
    }

    pub fn dock_btn_rects(g: &PetEngine) -> [LogicalRect; DOCK_BTN_COUNT] {
        let bar = Self::dock_bar_rect(g);
        let ws = [18.0, 82.0, 18.0, 22.0, 22.0, 22.0, 22.0, 22.0];
        let mut out = [LogicalRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        }; DOCK_BTN_COUNT];
        let mut cx = bar.x + 4.0;
        let cy = bar.y + 3.0;
        let bh = bar.h - 6.0;
        for i in 0..DOCK_BTN_COUNT {
            if i == DockBtn::Skill as usize {
                cx += 6.0;
            }
            out[i] = LogicalRect {
                x: cx,
                y: cy,
                w: ws[i],
                h: bh,
            };
            cx += ws[i] + 1.0;
        }
        out
    }

    pub fn hit_dock(g: &PetEngine, ui: &UiState, px: f32, py: f32) -> Option<DockBtn> {
        if ui.dock_alpha < 0.2 && !ui.picker_open {
            return None;
        }
        let rs = Self::dock_btn_rects(g);
        for (i, r) in rs.iter().enumerate() {
            if r.contains(px, py) {
                return Some(ALL_DOCK_BTNS[i]);
            }
        }
        None
    }

    pub fn dock_hint(assets: &AssetStore, g: &PetEngine, btn: DockBtn) -> String {
        match btn {
            DockBtn::Prev => "上一位角色".into(),
            DockBtn::Char => format!("选择角色（共 {} 位）", assets.chars.len()),
            DockBtn::Next => "下一位角色".into(),
            DockBtn::Skill => if g.auto_skill {
                "左键施法 · 右键弹射顶峰自动施法：开"
            } else {
                "左键施法 · 右键弹射顶峰自动施法：关"
            }
            .into(),
            DockBtn::Launch => "点按弹射 · 拖拽拉弓".into(),
            DockBtn::MoveMode => match g.move_mode {
                MoveMode::Edge => "模式：贴边（点击切自由）",
                MoveMode::Free => "模式：自由（点击切弹射）",
                MoveMode::Pinball => "模式：弹射（点击切贴边）",
            }
            .into(),
            DockBtn::AutoRotate => if g.auto_rotate {
                "自动轮播：开（每 5 分钟换人）"
            } else {
                "自动轮播：关（每 5 分钟换人）"
            }
            .into(),
            DockBtn::Quit => "退出".into(),
        }
    }

    pub fn picker_layout(g: &PetEngine) -> PickerLayout {
        let (cols, rows, cell_w, cell_h, gap, top_h, side_w, pad_x, thumb_scale) =
            if g.stage_w >= 1080.0 {
                (8usize, 2usize, 62.0f32, 62.0f32, 5.0f32, 28.0f32, 22.0f32, 12.0f32, 1.25f32)
            } else if g.stage_w >= 460.0 {
                (6, 2, 60.0, 60.0, 5.0, 26.0, 20.0, 10.0, 1.25)
            } else {
                (5, 2, 56.0, 54.0, 4.0, 24.0, 18.0, 8.0, 1.0)
            };
        let pw = side_w * 2.0 + pad_x + (cols as f32) * cell_w + ((cols - 1) as f32) * gap;
        let ph = top_h + (rows as f32) * cell_h + ((rows - 1) as f32) * gap + 8.0;

        let bar = Self::dock_bar_rect(g);
        let top_min = 56.0f32.min((g.stage_h - ph - 10.0).max(8.0));
        let px = (bar.x + bar.w * 0.5 - pw * 0.5)
            .clamp(10.0, (g.stage_w - pw - 10.0).max(10.0));
        let pet_top = g.unit.y - 54.0;

        // Always stay snuggled right against the character: prefer directly below the dock,
        // flip right above the character's head when near the bottom edge.
        let rect = if bar.y + bar.h + 6.0 + ph <= g.stage_h - 8.0 {
            LogicalRect {
                x: px,
                y: bar.y + bar.h + 6.0,
                w: pw,
                h: ph,
            }
        } else if pet_top - ph - 8.0 >= top_min {
            LogicalRect {
                x: px,
                y: pet_top - ph - 8.0,
                w: pw,
                h: ph,
            }
        } else if bar.x + bar.w + 10.0 + pw <= g.stage_w - 10.0 {
            LogicalRect {
                x: bar.x + bar.w + 10.0,
                y: (bar.y + bar.h - ph).clamp(top_min, (g.stage_h - ph - 8.0).max(top_min)),
                w: pw,
                h: ph,
            }
        } else if bar.x - 10.0 - pw >= 10.0 {
            LogicalRect {
                x: bar.x - 10.0 - pw,
                y: (bar.y + bar.h - ph).clamp(top_min, (g.stage_h - ph - 8.0).max(top_min)),
                w: pw,
                h: ph,
            }
        } else {
            LogicalRect {
                x: px,
                y: (pet_top - ph - 8.0).max(8.0),
                w: pw,
                h: ph,
            }
        };

        PickerLayout {
            cols,
            rows,
            cell_w,
            cell_h,
            gap,
            top_h,
            side_w,
            thumb_scale,
            rect,
        }
    }

    pub fn picker_page_size(g: &PetEngine) -> usize {
        let pl = Self::picker_layout(g);
        pl.cols * pl.rows
    }

    pub fn picker_rect(g: &PetEngine) -> LogicalRect {
        Self::picker_layout(g).rect
    }

    pub fn picker_close_rect(g: &PetEngine) -> LogicalRect {
        let pl = Self::picker_layout(g);
        let p = pl.rect;
        LogicalRect {
            x: p.x + p.w - 24.0,
            y: p.y + 5.0,
            w: 17.0,
            h: pl.top_h - 10.0,
        }
    }

    pub fn picker_gacha_rect(g: &PetEngine) -> LogicalRect {
        let pl = Self::picker_layout(g);
        let p = pl.rect;
        LogicalRect {
            x: p.x + p.w - 68.0,
            y: p.y + 5.0,
            w: 38.0,
            h: pl.top_h - 10.0,
        }
    }

    pub fn picker_filter_rect(g: &PetEngine, idx: usize) -> LogicalRect {
        let pl = Self::picker_layout(g);
        let p = pl.rect;
        LogicalRect {
            x: p.x + 10.0 + idx as f32 * 20.0,
            y: p.y + 5.0,
            w: 18.0,
            h: pl.top_h - 10.0,
        }
    }

    pub fn picker_cell_rect(g: &PetEngine, slot: usize) -> LogicalRect {
        let pl = Self::picker_layout(g);
        let p = pl.rect;
        let col = slot % pl.cols;
        let row = slot / pl.cols;
        let grid_w = (pl.cols as f32) * pl.cell_w + ((pl.cols - 1) as f32) * pl.gap;
        let start_x = p.x + (p.w - grid_w) * 0.5;
        LogicalRect {
            x: start_x + (col as f32) * (pl.cell_w + pl.gap),
            y: p.y + pl.top_h + (row as f32) * (pl.cell_h + pl.gap),
            w: pl.cell_w,
            h: pl.cell_h,
        }
    }

    pub fn picker_prev_rect(g: &PetEngine) -> LogicalRect {
        let pl = Self::picker_layout(g);
        let p = pl.rect;
        let grid_h = (pl.rows as f32) * pl.cell_h + ((pl.rows - 1) as f32) * pl.gap;
        LogicalRect {
            x: p.x + 4.0,
            y: p.y + pl.top_h,
            w: pl.side_w,
            h: grid_h,
        }
    }

    pub fn picker_next_rect(g: &PetEngine) -> LogicalRect {
        let pl = Self::picker_layout(g);
        let p = pl.rect;
        let grid_h = (pl.rows as f32) * pl.cell_h + ((pl.rows - 1) as f32) * pl.gap;
        LogicalRect {
            x: p.x + p.w - pl.side_w - 4.0,
            y: p.y + pl.top_h,
            w: pl.side_w,
            h: grid_h,
        }
    }

    pub fn interactive_rects(&self, g: &PetEngine, ui: &UiState) -> Vec<LogicalRect> {
        let mut regs = Vec::new();
        let pad = 34.0 * (SPRITE_SCALE / 3.0);
        let u = &g.unit;
        let is_sp = matches!(u.phase, PetPhase::SpecialLand | PetPhase::SpecialPose);
        let rw = if is_sp { 230.0 } else { pad * 2.3 };
        let rh = if is_sp { 230.0 } else { pad * 2.6 };
        let top = if is_sp { 125.0 } else { pad * 1.9 };
        regs.push(LogicalRect {
            x: u.x - rw * 0.5,
            y: u.y - top,
            w: rw,
            h: rh,
        });
        if ui.dock_alpha > 0.04 || ui.picker_open {
            let mut b = Self::dock_bar_rect(g);
            b.y -= 10.0;
            b.h += 34.0;
            regs.push(b.expanded(6.0));
        }
        if ui.picker_open {
            regs.push(Self::picker_rect(g).expanded(6.0));
        }
        if g.drag_active {
            let x0 = g.drag_origin.0.min(g.drag_curr.0) - 60.0;
            let y0 = g.drag_origin.1.min(g.drag_curr.1) - 60.0;
            let x1 = g.drag_origin.0.max(g.drag_curr.0) + 60.0;
            let y1 = g.drag_origin.1.max(g.drag_curr.1) + 60.0;
            regs.push(LogicalRect {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            });
        }
        regs
    }

    pub fn visual_bounds(&self, assets: &AssetStore, g: &PetEngine, ui: &UiState) -> LogicalRect {
        let mut x0 = g.stage_w;
        let mut y0 = g.stage_h;
        let mut x1 = 0.0f32;
        let mut y1 = 0.0f32;
        let mut include = |r: LogicalRect| {
            x0 = x0.min(r.x);
            y0 = y0.min(r.y);
            x1 = x1.max(r.x + r.w);
            y1 = y1.max(r.y + r.h);
        };
        for r in self.interactive_rects(g, ui) {
            include(r.expanded(18.0));
        }
        // Compute exact bounding box of the active sprite frame (handles huge special_pose frames cleanly!).
        let u = &g.unit;
        let sp = &assets.active_sprite;
        if sp.loaded_idx == Some(u.char_idx) {
            let seq_id = PetEngine::seq_for_unit(u) as usize;
            let fr = sp.seqs[seq_id]
                .sample(u.phase_t)
                .0
                .or_else(|| sp.seqs[0].sample(0.0).0);
            if let Some(f) = fr {
                let is_sp = matches!(u.phase, PetPhase::SpecialLand | PetPhase::SpecialPose);
                let mut dy = u.y;
                let sc = if is_sp {
                    special_draw_scale(f, SPRITE_SCALE, g.stage_h, &mut dy)
                } else if u.phase == PetPhase::SkillReady {
                    skill_ready_draw_scale(f, SPRITE_SCALE, g.stage_h, &mut dy) * 1.15
                } else {
                    SPRITE_SCALE * 1.15
                };
                let fw = if f.rot { f.h } else { f.w } as f32;
                let fh = if f.rot { f.w } else { f.h } as f32;
                let flip = !is_sp && u.facing_left;
                let (lx, rx) = if flip {
                    (-(f.ox as f32 + fw) * sc, -(f.ox as f32) * sc)
                } else {
                    ((f.ox as f32) * sc, (f.ox as f32 + fw) * sc)
                };
                let ty = (f.oy as f32) * sc;
                let by = (f.oy as f32 + fh) * sc;
                include(LogicalRect {
                    x: u.x + lx - 24.0,
                    y: dy + ty - 24.0,
                    w: (rx - lx) + 48.0,
                    h: (by - ty) + 48.0,
                });
            }
        }
        // Always include ground shadow & halo (may be far below pet during pinball jump).
        let sh_y = g.shadow_y();
        include(LogicalRect {
            x: g.unit.x - 56.0,
            y: sh_y - 20.0,
            w: 112.0,
            h: 40.0,
        });
        // Include BOTH backward elastic band AND forward launch arrow tip so dragging never clips!
        if g.drag_active {
            let dx = g.drag_origin.0 - g.drag_curr.0;
            let dy = g.drag_origin.1 - g.drag_curr.1;
            let pull = dx.hypot(dy).max(1.0);
            let power = (pull / 110.0).min(1.0);
            let arrow_len = 28.0 + power * 96.0;
            let (ux, uy) = (dx / pull, dy / pull);
            let tip_x = g.drag_origin.0 + ux * (arrow_len + 16.0);
            let tip_y = g.drag_origin.1 + uy * (arrow_len + 16.0);
            let back_x = g.drag_origin.0 - dx * 0.55;
            let back_y = g.drag_origin.1 - dy * 0.55;
            let bx0 = g.drag_origin.0.min(tip_x).min(back_x) - 24.0;
            let by0 = g.drag_origin.1.min(tip_y).min(back_y) - 24.0;
            let bx1 = g.drag_origin.0.max(tip_x).max(back_x) + 24.0;
            let by1 = g.drag_origin.1.max(tip_y).max(back_y) + 24.0;
            include(LogicalRect {
                x: bx0,
                y: by0,
                w: bx1 - bx0,
                h: by1 - by0,
            });
        }
        if g.speech.t > 0.0 && !g.speech.text.is_empty() && !ui.picker_open {
            include(LogicalRect {
                x: (g.unit.x - 150.0).max(0.0),
                y: (g.unit.y - 300.0).max(0.0),
                w: 300.0,
                h: 310.0,
            });
        }
        for rg in &g.skill_rings {
            let pad = rg.start_r.max(rg.max_r) * 1.15 + 36.0;
            include(LogicalRect {
                x: rg.x - pad,
                y: rg.y - pad,
                w: pad * 2.0,
                h: pad * 2.0,
            });
        }
        for pt in &g.particles {
            include(LogicalRect {
                x: pt.x - 20.0,
                y: pt.y - 20.0,
                w: 40.0,
                h: 40.0,
            });
        }
        if x1 <= x0 || y1 <= y0 {
            return LogicalRect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            };
        }
        x0 = x0.clamp(0.0, g.stage_w);
        y0 = y0.clamp(0.0, g.stage_h);
        x1 = x1.clamp(x0, g.stage_w);
        y1 = y1.clamp(y0, g.stage_h);
        LogicalRect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    pub fn render_scene(
        &mut self,
        pm: &mut Pixmap,
        assets: &AssetStore,
        g: &PetEngine,
        ui: &UiState,
        dark_theme: bool,
        dpr: f32,
        offset: (f32, f32),
    ) {
        let th = make_theme(dark_theme);
        let (ox, oy) = offset;
        let xf = Transform::from_scale(dpr, dpr).pre_translate(ox, oy);
        let sh_y = g.shadow_y();

        // 1. Slingshot Aim Indicator
        if g.drag_active {
            let dx = g.drag_origin.0 - g.drag_curr.0;
            let dy = g.drag_origin.1 - g.drag_curr.1;
            let pull = dx.hypot(dy);
            if pull >= 4.0 {
                let power = (pull / 110.0).min(1.0);
                let ac = Color::from_rgba(
                    0.32 + power * 0.64,
                    0.82 - power * 0.46,
                    0.48 - power * 0.24,
                    0.95,
                )
                .unwrap();
                let (ux, uy) = (dx / pull, dy / pull);
                let (cx, cy) = g.drag_origin;

                let mut pb = PathBuilder::new();
                pb.move_to(cx, cy);
                pb.line_to(cx - dx * 0.5, cy - dy * 0.5);
                if let Some(path) = pb.finish() {
                    let st = Stroke {
                        width: 1.5,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint_solid(with_alpha(ac, 0.38)), &st, xf, None);
                }

                let arrow_len = 28.0 + power * 96.0;
                let dots = 5 + (power * 4.0) as usize;
                for i in 1..=dots {
                    let t = i as f32 / (dots + 1) as f32;
                    let sz = 3.2 - t * 1.1;
                    if let Some(ep) =
                        ellipse_path(cx + ux * arrow_len * t, cy + uy * arrow_len * t, sz, sz)
                    {
                        pm.fill_path(
                            &ep,
                            &paint_solid(with_alpha(ac, 0.94 - t * 0.25)),
                            FillRule::Winding,
                            xf,
                            None,
                        );
                    }
                }
                let (tx, ty) = (cx + ux * arrow_len, cy + uy * arrow_len);
                let (px, py) = (-uy, ux);
                let mut hb = PathBuilder::new();
                hb.move_to(tx + ux * 5.0, ty + uy * 5.0);
                hb.line_to(tx - ux * 4.0 + px * 5.0, ty - uy * 4.0 + py * 5.0);
                hb.line_to(tx - ux * 4.0 - px * 5.0, ty - uy * 4.0 - py * 5.0);
                hb.close();
                if let Some(hp) = hb.finish() {
                    pm.fill_path(&hp, &paint_solid(ac), FillRule::Winding, xf, None);
                }
            }
        }

        // 2. Crisp 6x6 Elemental Skill Rings (behind sprite; Target lock-on brackets draw in foreground)
        for rg in &g.skill_rings {
            if !(rg.shape == SkillShape::Target && rg.layer == 0) {
                draw_skill_ring(pm, rg, dark_theme, xf);
            }
        }

        // 3. Render Solo ★5 Companion
        {
            let u = &g.unit;
            let is_sp = matches!(u.phase, PetPhase::SpecialLand | PetPhase::SpecialPose);
            let ec = assets
                .chars
                .get(u.char_idx)
                .map(|m| elem_fx_color(m.elem, dark_theme))
                .unwrap_or_else(|| elem_fx_color(Element::Fire, dark_theme));

            // Clean oval ground shadow following 2D feet (drops to floor during pinball jump)
            let hop_lift = if u.phase == PetPhase::HappyHop {
                (u.phase_t * 7.2).sin().abs() * 16.0
            } else {
                0.0
            };
            let height_above = (sh_y - u.y).max(0.0) + hop_lift;
            let air_k = (1.0 - height_above / 260.0).clamp(0.35, 1.0);
            let srx = 10.5 * SPRITE_SCALE * air_k;
            let sry = 3.3 * SPRITE_SCALE * air_k;
            if let Some(sh) = ellipse_path(u.x, sh_y + 1.0, srx, sry) {
                pm.fill_path(
                    &sh,
                    &paint_solid(Color::from_rgba8(15, 20, 36, (68.0 * air_k) as u8)),
                    FillRule::Winding,
                    xf,
                    None,
                );
            }

            // Delicate hairline ground halo ring only when hovered (keeps skill rings uncluttered)
            if !is_sp && ui.dock_alpha > 0.04 {
                let body_r = assets.active_sprite.unit_body_r.max(8.0);
                let rx = body_r * 1.48 * SPRITE_SCALE;
                let ry = rx * 0.30;
                if let Some(hp) = ellipse_path(u.x, sh_y + 1.0, rx, ry) {
                    let st = Stroke {
                        width: 1.5,
                        ..Stroke::default()
                    };
                    pm.stroke_path(
                        &hp,
                        &paint_solid(with_alpha(ec, 0.52 * ui.dock_alpha)),
                        &st,
                        xf,
                        None,
                    );
                }
            }

            // Pure crisp nearest-neighbor original pixel sprite
            let sp = &assets.active_sprite;
            if sp.loaded_idx == Some(u.char_idx) {
                if let Some(std_pm) = &sp.std_pm {
                    let seq_id = PetEngine::seq_for_unit(u) as usize;
                    let fr = sp.seqs[seq_id]
                        .sample(u.phase_t)
                        .0
                        .or_else(|| sp.seqs[0].sample(0.0).0);
                    if let Some(f) = fr {
                        let walk_bob = if u.phase == PetPhase::Stroll {
                            -(u.phase_t * 14.0).sin().abs() * 1.6
                        } else if u.phase == PetPhase::HappyHop {
                            -(u.phase_t * 7.2).sin().abs() * 16.0
                        } else if u.phase == PetPhase::Nap {
                            1.5
                        } else if u.phase == PetPhase::DragMove {
                            -5.0
                        } else {
                            0.0
                        };
                        let mut dy = u.y + walk_bob;
                        let (sx, sy) = if is_sp {
                            let sc = special_draw_scale(f, SPRITE_SCALE, g.stage_h, &mut dy);
                            (sc, sc)
                        } else if u.phase == PetPhase::Nap {
                            let breath = (u.phase_t * 2.4).sin();
                            (
                                SPRITE_SCALE * (1.05 - 0.025 * breath),
                                SPRITE_SCALE * (0.94 + 0.03 * breath),
                            )
                        } else if u.phase == PetPhase::HappyHop {
                            let s = (u.phase_t * 7.2).sin().abs();
                            let sq = (0.14 - s * 0.14).max(0.0);
                            (SPRITE_SCALE * (1.0 + sq), SPRITE_SCALE * (1.0 - sq))
                        } else {
                            let base = if u.phase == PetPhase::SkillReady {
                                skill_ready_draw_scale(f, SPRITE_SCALE, g.stage_h, &mut dy)
                            } else {
                                SPRITE_SCALE
                            };
                            if u.squash_t > 0.0 {
                                let k = (u.squash_t * std::f32::consts::PI).sin() * 0.12;
                                (base * (1.0 + k), base * (1.0 - k))
                            } else {
                                (base, base)
                            }
                        };
                        let rot_deg = match u.phase {
                            PetPhase::PinballBounce => u.vy.atan2(u.vx) * 6.5,
                            PetPhase::Nap => 4.2 * (u.phase_t * 1.1).sin(),
                            PetPhase::HappyHop => (u.phase_t * 7.2).cos() * 4.5,
                            PetPhase::LookAround => {
                                (if u.facing_left { -1.0 } else { 1.0 })
                                    * 5.0
                                    * (u.phase_t * 3.0).sin().abs()
                            }
                            _ => 0.0,
                        };
                        let flip = !is_sp && u.facing_left;
                        self.draw_pixel_sprite_frame(
                            pm,
                            u.char_idx,
                            std_pm,
                            sp.sp_pm.as_ref(),
                            f,
                            u.x,
                            dy,
                            sx,
                            sy,
                            flip,
                            rot_deg,
                            dpr,
                            offset,
                        );
                    }
                }
            }
        }

        // 3b. Foreground Target Lock-On Reticles & Crisp Elemental Pixel Particles
        for rg in &g.skill_rings {
            if rg.shape == SkillShape::Target && rg.layer == 0 {
                draw_skill_ring(pm, rg, dark_theme, xf);
            }
        }
        for pt in &g.particles {
            draw_pixel_particle(pm, pt, dark_theme, xf);
        }

        // 4. Matte Left-Accent Original Japanese Speech Bubble
        if g.speech.t > 0.0 && !g.speech.text.is_empty() && !ui.picker_open {
            let font_px = 10.8 * dpr;
            let line_h = 14.6 * dpr;
            let (tw_px, th_px, tkey) = self.get_or_shape_text(
                &g.speech.text,
                font_px,
                line_h,
                false,
                Some(218.0 * dpr),
            );
            let bw = (tw_px / dpr + 24.0).clamp(76.0, 246.0);
            let bh = (th_px / dpr + 14.0).clamp(28.0, 82.0);
            let u = &g.unit;
            let head_off = 25.0 * SPRITE_SCALE + 16.0;
            let sr = LogicalRect {
                x: (u.x - bw * 0.5).clamp(10.0, (g.stage_w - bw - 10.0).max(10.0)),
                y: (u.y - head_off - bh).clamp(10.0, (g.stage_h - bh - 70.0).max(10.0)),
                w: bw,
                h: bh,
            };

            let elapsed = g.speech.max_t - g.speech.t;
            let mut al = 1.0f32;
            if elapsed < 0.12 {
                al = 0.25 + 0.75 * (elapsed / 0.12);
            }
            if g.speech.t < 0.35 {
                al = g.speech.t / 0.35;
            }
            al = al.clamp(0.0, 1.0);
            let ec = elem_fx_color(g.speech.elem.unwrap_or(Element::Fire), dark_theme);

            fill_rrect(
                pm,
                LogicalRect {
                    x: sr.x + 1.0,
                    y: sr.y + 2.0,
                    w: sr.w,
                    h: sr.h,
                },
                6.0,
                with_alpha(th.shadow, al),
                xf,
            );
            fill_rrect(pm, sr, 6.0, with_alpha(th.bg, al), xf);
            stroke_rrect(pm, sr, 6.0, 1.1, with_alpha(th.border, al), xf);

            let tx = u.x.clamp(sr.x + 14.0, sr.x + sr.w - 14.0);
            let mut tb = PathBuilder::new();
            tb.move_to(tx - 4.5, sr.y + sr.h - 0.6);
            tb.line_to(tx, sr.y + sr.h + 4.8);
            tb.line_to(tx + 4.5, sr.y + sr.h - 0.6);
            tb.close();
            if let Some(tp) = tb.finish() {
                pm.fill_path(&tp, &paint_solid(with_alpha(th.bg, al)), FillRule::Winding, xf, None);
            }

            fill_rrect(
                pm,
                LogicalRect {
                    x: sr.x + 3.5,
                    y: sr.y + 5.0,
                    w: 2.6,
                    h: sr.h - 10.0,
                },
                1.3,
                with_alpha(ec, al),
                xf,
            );

            self.draw_cached_text(
                pm,
                &tkey,
                ox + sr.x + 12.0,
                oy + sr.y + 7.0,
                with_alpha(th.fg, al),
                dpr,
                Some(ox + sr.x + sr.w - 6.0),
            );
        }

        // 5. Responsive Translucent 2-Row Character Drawer (10–16 cards/page)
        if ui.picker_open {
            let pl = Self::picker_layout(g);
            let pr = pl.rect;
            let page_size = pl.cols * pl.rows;
            let list = assets.filter(ui.picker_filter, &g.favs, &ui.picker_search);
            let total = list.len();
            let pages = ((total + page_size - 1) / page_size).max(1);
            let page = ui.picker_page.min(pages - 1);

            fill_rrect(
                pm,
                LogicalRect {
                    x: pr.x + 1.0,
                    y: pr.y + 2.5,
                    w: pr.w,
                    h: pr.h,
                },
                10.0,
                with_alpha(th.shadow, 0.8),
                xf,
            );
            // Airy translucent surface so desktop content remains gently visible behind it.
            fill_rrect(pm, pr, 10.0, with_alpha(th.bg, 0.86), xf);
            stroke_rrect(pm, pr, 10.0, 1.0, with_alpha(th.border, 0.9), xf);

            for i in 0..8 {
                let fr = Self::picker_filter_rect(g, i);
                let val = if i == 0 {
                    -1
                } else if i == 1 {
                    -2
                } else {
                    i as i32 - 2
                };
                let active = ui.picker_filter == val;
                if active {
                    fill_rrect(pm, fr, 4.5, th.card_hover, xf);
                    stroke_rrect(pm, fr, 4.5, 1.0, th.accent, xf);
                }
                if i == 0 {
                    self.draw_text_centered(
                        pm,
                        "全",
                        fr,
                        9.6,
                        active,
                        if active { th.fg } else { th.muted },
                        dpr,
                        ox,
                        oy,
                    );
                } else if i == 1 {
                    self.draw_text_centered(
                        pm,
                        "★",
                        fr,
                        10.4,
                        true,
                        Color::from_rgba8(245, 198, 56, 255),
                        dpr,
                        ox,
                        oy,
                    );
                } else {
                    let (cx, cy) = fr.center();
                    let rad = if active { 4.4 } else { 3.5 };
                    if let Some(ep) = ellipse_path(cx, cy, rad, rad) {
                        pm.fill_path(
                            &ep,
                            &paint_solid(Element::from_i32(i as i32 - 2).color()),
                            FillRule::Winding,
                            xf,
                            None,
                        );
                    }
                }
            }

            // Page / search indicator nestled cleanly between filters and ★抽
            let mid = if ui.picker_search.is_empty() {
                if pr.w >= 540.0 {
                    format!("{} / {}  ·  共 {} 位  ·  输入搜索 / 右键收藏", page + 1, pages, total)
                } else {
                    format!("{}/{} ({})", page + 1, pages, total)
                }
            } else {
                format!("{} ({})", ui.picker_search, total)
            };
            let mid_x = pr.x + 174.0;
            let mid_w = (pr.w - 68.0 - 174.0 - 6.0).max(48.0);
            self.draw_text_centered(
                pm,
                &mid,
                LogicalRect {
                    x: mid_x,
                    y: pr.y + 5.0,
                    w: mid_w,
                    h: pl.top_h - 10.0,
                },
                9.2,
                false,
                th.muted,
                dpr,
                ox,
                oy,
            );

            let gr = Self::picker_gacha_rect(g);
            fill_rrect(pm, gr, 4.5, th.card, xf);
            stroke_rrect(pm, gr, 4.5, 1.0, Color::from_rgba8(235, 184, 52, 255), xf);
            self.draw_text_centered(
                pm,
                "★抽",
                gr,
                9.4,
                true,
                Color::from_rgba8(240, 190, 56, 255),
                dpr,
                ox,
                oy,
            );

            let xr = Self::picker_close_rect(g);
            let mut xb = PathBuilder::new();
            xb.move_to(xr.x + 4.5, xr.y + 4.5);
            xb.line_to(xr.x + xr.w - 4.5, xr.y + xr.h - 4.5);
            xb.move_to(xr.x + xr.w - 4.5, xr.y + 4.5);
            xb.line_to(xr.x + 4.5, xr.y + xr.h - 4.5);
            if let Some(xp) = xb.finish() {
                let st = Stroke {
                    width: 1.5,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                };
                pm.stroke_path(&xp, &paint_solid(th.muted), &st, xf, None);
            }

            // Left / Right crisp chevron buttons flanking the 2-row character grid
            let prev_r = Self::picker_prev_rect(g);
            let next_r = Self::picker_next_rect(g);
            self.draw_text_centered(
                pm,
                "◀",
                prev_r,
                10.5,
                false,
                if page > 0 { th.fg } else { with_alpha(th.muted, 0.45) },
                dpr,
                ox,
                oy,
            );
            self.draw_text_centered(
                pm,
                "▶",
                next_r,
                10.5,
                false,
                if page + 1 < pages {
                    th.fg
                } else {
                    with_alpha(th.muted, 0.45)
                },
                dpr,
                ox,
                oy,
            );

            let cur_ci = g.unit.char_idx;
            let draw_sz = (THUMB_CELL as f32) * pl.thumb_scale;
            for s in 0..page_size {
                let idx_in_list = page * page_size + s;
                if idx_in_list >= total {
                    break;
                }
                let ci = list[idx_in_list];
                let Some(cm) = assets.chars.get(ci) else {
                    continue;
                };
                let cell = Self::picker_cell_rect(g, s);
                let is_cur = ci == cur_ci;
                let is_hov = ui.picker_hover_cell == Some(s);
                fill_rrect(
                    pm,
                    cell,
                    7.0,
                    with_alpha(if is_hov { th.card_hover } else { th.card }, 0.90),
                    xf,
                );
                stroke_rrect(
                    pm,
                    cell,
                    7.0,
                    if is_cur { 1.6 } else { 0.85 },
                    if is_cur { cm.elem.color() } else { th.border },
                    xf,
                );

                if let Some(thumbs) = &assets.thumbs {
                    let tx = (ci as u32 % THUMB_COLS) * THUMB_CELL;
                    let ty = (ci as u32 / THUMB_COLS) * THUMB_CELL;
                    if let Some(sub) = crop_sub_pixmap(
                        thumbs,
                        tx as i32,
                        ty as i32,
                        THUMB_CELL as i32,
                        THUMB_CELL as i32,
                    ) {
                        let pxf = xf
                            .pre_translate(
                                (cell.x + (cell.w - draw_sz) * 0.5).round(),
                                (cell.y + 3.0).round(),
                            )
                            .pre_scale(pl.thumb_scale, pl.thumb_scale);
                        let paint = PixmapPaint {
                            quality: FilterQuality::Nearest,
                            ..PixmapPaint::default()
                        };
                        pm.draw_pixmap(0, 0, sub.as_ref(), &paint, pxf, None);
                    }
                }

                if g.favs.get(ci).copied().unwrap_or(false) {
                    self.draw_text_centered(
                        pm,
                        "★",
                        LogicalRect {
                            x: cell.x + cell.w - 13.0,
                            y: cell.y + 2.0,
                            w: 11.0,
                            h: 11.0,
                        },
                        9.0,
                        true,
                        Color::from_rgba8(245, 198, 56, 255),
                        dpr,
                        ox,
                        oy,
                    );
                }

                self.draw_text_centered(
                    pm,
                    &cm.name_jp,
                    LogicalRect {
                        x: cell.x + 2.0,
                        y: cell.y + cell.h - 15.5,
                        w: cell.w - 4.0,
                        h: 13.5,
                    },
                    if pl.cell_w >= 60.0 { 8.6 } else { 8.0 },
                    is_cur,
                    if is_cur { th.fg } else { th.muted },
                    dpr,
                    ox,
                    oy,
                );
            }
        }

        // 7. Whisper-Clean Solo Vector-Icon Hover Dock
        if ui.dock_alpha > 0.02 || ui.picker_open {
            let al = if ui.picker_open { 1.0 } else { ui.dock_alpha };
            let bar = Self::dock_bar_rect(g);
            let rs = Self::dock_btn_rects(g);
            let m = assets.chars.get(g.unit.char_idx);
            let ec = m.map(|c| elem_fx_color(c.elem, dark_theme)).unwrap_or(th.accent);

            fill_rrect(
                pm,
                LogicalRect {
                    x: bar.x + 0.5,
                    y: bar.y + 2.0,
                    w: bar.w,
                    h: bar.h,
                },
                7.0,
                with_alpha(th.shadow, al),
                xf,
            );
            fill_rrect(pm, bar, 7.0, with_alpha(th.bg, al), xf);
            stroke_rrect(pm, bar, 7.0, 1.1, with_alpha(th.border, al), xf);

            let sep_x = rs[DockBtn::Next as usize].x + rs[DockBtn::Next as usize].w + 3.5;
            let mut sb = PathBuilder::new();
            sb.move_to(sep_x, bar.y + 6.0);
            sb.line_to(sep_x, bar.y + bar.h - 6.0);
            if let Some(sp) = sb.finish() {
                pm.stroke_path(
                    &sp,
                    &paint_solid(with_alpha(th.border, al)),
                    &Stroke {
                        width: 1.0,
                        ..Stroke::default()
                    },
                    xf,
                    None,
                );
            }

            let icon_stroke = Stroke {
                width: 1.45,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };

            for (i, btn) in ALL_DOCK_BTNS.iter().enumerate() {
                let r = rs[i];
                let is_hov = ui.hovered_dock == Some(*btn);
                if is_hov || (*btn == DockBtn::Char && ui.picker_open) {
                    fill_rrect(pm, r, 5.0, with_alpha(th.card_hover, al), xf);
                }
                let (cx, cy) = r.center();
                match btn {
                    DockBtn::Prev => {
                        let mut pb = PathBuilder::new();
                        pb.move_to(cx + 2.0, cy - 3.8);
                        pb.line_to(cx - 2.0, cy);
                        pb.line_to(cx + 2.0, cy + 3.8);
                        if let Some(p) = pb.finish() {
                            pm.stroke_path(&p, &paint_solid(with_alpha(th.fg, al)), &icon_stroke, xf, None);
                        }
                    }
                    DockBtn::Next => {
                        let mut pb = PathBuilder::new();
                        pb.move_to(cx - 2.0, cy - 3.8);
                        pb.line_to(cx + 2.0, cy);
                        pb.line_to(cx - 2.0, cy + 3.8);
                        if let Some(p) = pb.finish() {
                            pm.stroke_path(&p, &paint_solid(with_alpha(th.fg, al)), &icon_stroke, xf, None);
                        }
                    }
                    DockBtn::Char => {
                        let nm = m.map(|c| c.name_jp.as_str()).unwrap_or("★5");
                        let (tw_px, th_px, tkey) =
                            self.get_or_shape_text(nm, 10.0 * dpr, 13.0 * dpr, true, None);
                        let tw = (tw_px / dpr).min(r.w - 15.0);
                        let gw = 9.0 + tw;
                        let sx = (r.x + (r.w - gw) * 0.5).max(r.x + 4.0);
                        if let Some(dot) = ellipse_path(sx + 3.0, cy, 3.0, 3.0) {
                            pm.fill_path(&dot, &paint_solid(with_alpha(ec, al)), FillRule::Winding, xf, None);
                        }
                        self.draw_cached_text(
                            pm,
                            &tkey,
                            ox + sx + 8.5,
                            oy + cy - (th_px / dpr) * 0.5,
                            with_alpha(th.fg, al),
                            dpr,
                            Some(ox + r.x + r.w - 2.0),
                        );
                    }
                    DockBtn::Skill => {
                        let col = if g.auto_skill {
                            ec
                        } else if is_hov {
                            th.fg
                        } else {
                            th.muted
                        };
                        let mut pb = PathBuilder::new();
                        pb.move_to(cx + 1.0, cy - 5.0);
                        pb.line_to(cx - 3.0, cy + 0.4);
                        pb.line_to(cx + 0.2, cy + 0.4);
                        pb.line_to(cx - 1.2, cy + 5.0);
                        pb.line_to(cx + 3.2, cy - 0.7);
                        pb.line_to(cx, cy - 0.7);
                        pb.close();
                        if let Some(p) = pb.finish() {
                            pm.fill_path(&p, &paint_solid(with_alpha(col, al)), FillRule::Winding, xf, None);
                        }
                        if g.auto_skill {
                            let pip = if dark_theme {
                                Color::from_rgba8(88, 212, 152, 255)
                            } else {
                                Color::from_rgba8(38, 162, 104, 255)
                            };
                            if let Some(dot) = ellipse_path(r.x + r.w - 4.0, r.y + 4.0, 2.0, 2.0) {
                                pm.fill_path(&dot, &paint_solid(with_alpha(pip, al)), FillRule::Winding, xf, None);
                            }
                        }
                    }
                    DockBtn::Launch => {
                        let mut pb = PathBuilder::new();
                        pb.move_to(cx - 4.0, cy + 3.8);
                        pb.line_to(cx + 3.6, cy - 3.8);
                        pb.move_to(cx - 0.2, cy - 3.8);
                        pb.line_to(cx + 3.6, cy - 3.8);
                        pb.line_to(cx + 3.6, cy);
                        if let Some(p) = pb.finish() {
                            pm.stroke_path(
                                &p,
                                &paint_solid(with_alpha(th.accent, al)),
                                &icon_stroke,
                                xf,
                                None,
                            );
                        }
                        if let Some(d) = ellipse_path(cx - 4.0, cy + 3.8, 1.8, 1.8) {
                            pm.fill_path(&d, &paint_solid(with_alpha(th.accent, al)), FillRule::Winding, xf, None);
                        }
                    }
                    DockBtn::MoveMode => match g.move_mode {
                        MoveMode::Edge => {
                            let col = if dark_theme {
                                Color::from_rgba8(88, 212, 152, 255)
                            } else {
                                Color::from_rgba8(38, 162, 104, 255)
                            };
                            let mut pb = PathBuilder::new();
                            pb.move_to(cx - 4.6, cy + 3.6);
                            pb.line_to(cx + 4.6, cy + 3.6);
                            if let Some(p) = pb.finish() {
                                pm.stroke_path(&p, &paint_solid(with_alpha(col, al)), &icon_stroke, xf, None);
                            }
                            if let Some(dot) = ellipse_path(cx, cy - 0.6, 2.4, 2.4) {
                                pm.fill_path(&dot, &paint_solid(with_alpha(col, al)), FillRule::Winding, xf, None);
                            }
                        }
                        MoveMode::Free => {
                            let col = th.accent;
                            let mut pb = PathBuilder::new();
                            pb.move_to(cx, cy - 4.2);
                            pb.line_to(cx, cy + 4.2);
                            pb.move_to(cx - 4.2, cy);
                            pb.line_to(cx + 4.2, cy);
                            if let Some(p) = pb.finish() {
                                pm.stroke_path(&p, &paint_solid(with_alpha(col, al)), &icon_stroke, xf, None);
                            }
                            if let Some(dot) = ellipse_path(cx, cy, 1.7, 1.7) {
                                pm.fill_path(&dot, &paint_solid(with_alpha(col, al)), FillRule::Winding, xf, None);
                            }
                        }
                        MoveMode::Pinball => {
                            let col = ec;
                            if !is_hov {
                                fill_rrect(
                                    pm,
                                    r,
                                    5.0,
                                    with_alpha(col, if dark_theme { 0.16 } else { 0.13 } * al),
                                    xf,
                                );
                            }
                            let mut pb = PathBuilder::new();
                            pb.move_to(cx - 4.4, cy - 2.4);
                            pb.line_to(cx - 0.6, cy + 3.6);
                            pb.line_to(cx + 4.0, cy - 3.2);
                            if let Some(p) = pb.finish() {
                                pm.stroke_path(&p, &paint_solid(with_alpha(col, al)), &icon_stroke, xf, None);
                            }
                            if let Some(dot) = ellipse_path(cx + 4.0, cy - 3.2, 1.8, 1.8) {
                                pm.fill_path(&dot, &paint_solid(with_alpha(col, al)), FillRule::Winding, xf, None);
                            }
                        }
                    },
                    DockBtn::AutoRotate => {
                        let on_col = if dark_theme {
                            Color::from_rgba8(88, 212, 152, 255)
                        } else {
                            Color::from_rgba8(38, 162, 104, 255)
                        };
                        if g.auto_rotate && !is_hov {
                            fill_rrect(
                                pm,
                                r,
                                5.0,
                                with_alpha(on_col, if dark_theme { 0.18 } else { 0.14 } * al),
                                xf,
                            );
                        }
                        let col = if g.auto_rotate {
                            on_col
                        } else if is_hov {
                            th.fg
                        } else {
                            th.muted
                        };
                        // Crisp 285-degree clockwise circular arrow (↻)
                        let rad = 3.8f32;
                        let a0 = 38.0f32.to_radians();
                        let a1 = 324.0f32.to_radians();
                        let steps = 16usize;
                        let mut pb = PathBuilder::new();
                        for s in 0..=steps {
                            let a = a0 + (a1 - a0) * (s as f32 / steps as f32);
                            let px = cx + rad * a.cos();
                            let py = cy + rad * a.sin();
                            if s == 0 {
                                pb.move_to(px, py);
                            } else {
                                pb.line_to(px, py);
                            }
                        }
                        let ex = cx + rad * a1.cos();
                        let ey = cy + rad * a1.sin();
                        pb.move_to(ex - 0.1, ey - 2.6);
                        pb.line_to(ex + 0.1, ey + 0.1);
                        pb.line_to(ex - 2.6, ey + 0.2);
                        if let Some(p) = pb.finish() {
                            pm.stroke_path(
                                &p,
                                &paint_solid(with_alpha(col, al)),
                                &icon_stroke,
                                xf,
                                None,
                            );
                        }
                    }
                    DockBtn::Quit => {
                        let col = with_alpha(th.muted, al);
                        let mut pb = PathBuilder::new();
                        pb.move_to(cx - 3.2, cy - 3.2);
                        pb.line_to(cx + 3.2, cy + 3.2);
                        pb.move_to(cx + 3.2, cy - 3.2);
                        pb.line_to(cx - 3.2, cy + 3.2);
                        if let Some(p) = pb.finish() {
                            pm.stroke_path(&p, &paint_solid(col), &icon_stroke, xf, None);
                        }
                    }
                }
            }

            if !ui.picker_open {
                if let Some(hbtn) = ui.hovered_dock {
                    let hint = Self::dock_hint(assets, g, hbtn);
                    let (hw_px, _, _) =
                        self.get_or_shape_text(&hint, 9.6 * dpr, 13.0 * dpr, false, None);
                    let hw = hw_px / dpr + 16.0;
                    let hr = LogicalRect {
                        x: (bar.x + bar.w * 0.5 - hw * 0.5)
                            .clamp(8.0, (g.stage_w - hw - 8.0).max(8.0)),
                        y: bar.y + bar.h + 4.0,
                        w: hw,
                        h: 19.0,
                    };
                    fill_rrect(pm, hr, 5.0, with_alpha(th.bg, al), xf);
                    stroke_rrect(pm, hr, 5.0, 0.9, with_alpha(th.border, al), xf);
                    self.draw_text_centered(
                        pm,
                        &hint,
                        hr,
                        9.6,
                        false,
                        with_alpha(th.muted, al),
                        dpr,
                        ox,
                        oy,
                    );
                }
            }
        }
    }
}
