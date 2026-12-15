use crate::vfx::VfxAsset;
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::{Color, Pixmap};

pub const THUMB_COLS: u32 = 16;
pub const THUMB_CELL: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Fire = 0,
    Water = 1,
    Thunder = 2,
    Wind = 3,
    Light = 4,
    Dark = 5,
}

impl Element {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Fire,
            1 => Self::Water,
            2 => Self::Thunder,
            3 => Self::Wind,
            4 => Self::Light,
            _ => Self::Dark,
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Fire => Color::from_rgba8(242, 96, 72, 255),
            Self::Water => Color::from_rgba8(66, 170, 244, 255),
            Self::Thunder => Color::from_rgba8(244, 198, 56, 255),
            Self::Wind => Color::from_rgba8(78, 206, 128, 255),
            Self::Light => Color::from_rgba8(246, 224, 124, 255),
            Self::Dark => Color::from_rgba8(176, 114, 240, 255),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqKind {
    Loop,
    Once,
    Pass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitSeq {
    Neutral = 0,
    WalkFront = 1,
    SkillReady = 2,
    Kachidoki = 3,
    SpecialLand = 4,
    SpecialPose = 5,
}

pub const UNIT_SEQ_COUNT: usize = 6;

const UNIT_SEQ_NAMES: [&str; UNIT_SEQ_COUNT] = [
    "neutral",
    "walk_front",
    "skill_ready",
    "kachidoki",
    "special_land",
    "special_pose",
];

#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub sheet: u8, // 0 = std.png, 1 = sp.png
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub ox: i32,
    pub oy: i32,
    pub rot: bool,
    pub hold_ticks: i32,
}

#[derive(Debug, Clone)]
pub struct Sequence {
    pub kind: SeqKind,
    pub frames: Vec<Frame>,
    pub total_ticks: i32,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            kind: SeqKind::Loop,
            frames: Vec::new(),
            total_ticks: 0,
        }
    }
}

impl Sequence {
    pub fn sample(&self, elapsed_sec: f32) -> (Option<&Frame>, bool) {
        if self.frames.is_empty() || self.total_ticks <= 0 {
            return (None, true);
        }
        let mut t = (elapsed_sec * 60.0).floor() as i32;
        if t < 0 {
            t = 0;
        }
        if self.kind == SeqKind::Loop {
            t %= self.total_ticks;
        } else if t >= self.total_ticks {
            return (self.frames.last(), true);
        }
        let mut acc = 0;
        for f in &self.frames {
            acc += f.hold_ticks;
            if t < acc {
                return (Some(f), false);
            }
        }
        (self.frames.last(), false)
    }
}

#[derive(Debug, Clone)]
pub struct CharMeta {
    pub devname: String,
    pub name_jp: String,
    pub title_jp: String,
    pub elem: Element,
    pub has_special: bool,
    pub curated_lines: Vec<String>,
}

pub struct UnitSprite {
    pub loaded_idx: Option<usize>,
    pub unit_body_r: f32,
    pub std_pm: Option<Pixmap>,
    pub sp_pm: Option<Pixmap>,
    pub seqs: [Sequence; UNIT_SEQ_COUNT],
}

impl Default for UnitSprite {
    fn default() -> Self {
        Self {
            loaded_idx: None,
            unit_body_r: 8.3,
            std_pm: None,
            sp_pm: None,
            seqs: std::array::from_fn(|_| Sequence::default()),
        }
    }
}

pub struct AssetStore {
    pub assets_dir: PathBuf,
    pub chars: Vec<CharMeta>,
    pub thumbs: Option<Pixmap>,
    pub active_sprite: UnitSprite,
    active_vfx: Option<(usize, VfxAsset)>,
}

pub fn load_png_pixmap(path: &Path) -> Option<Pixmap> {
    let file = fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(file);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let w = info.width;
    let h = info.height;
    let mut pm = Pixmap::new(w, h)?;
    let dst = pm.data_mut();
    let src = &buf[..info.buffer_size()];
    let pixels = (w * h) as usize;
    match info.color_type {
        png::ColorType::Rgba => {
            for i in 0..pixels {
                let s = i * 4;
                let a = src[s + 3] as u16;
                // tiny-skia expects premultiplied RGBA8888.
                dst[s] = ((src[s] as u16 * a + 127) / 255) as u8;
                dst[s + 1] = ((src[s + 1] as u16 * a + 127) / 255) as u8;
                dst[s + 2] = ((src[s + 2] as u16 * a + 127) / 255) as u8;
                dst[s + 3] = a as u8;
            }
        }
        png::ColorType::Rgb => {
            for i in 0..pixels {
                let s = i * 3;
                let d = i * 4;
                dst[d] = src[s];
                dst[d + 1] = src[s + 1];
                dst[d + 2] = src[s + 2];
                dst[d + 3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for i in 0..pixels {
                let s = i * 2;
                let d = i * 4;
                let a = src[s + 1] as u16;
                let g = ((src[s] as u16 * a + 127) / 255) as u8;
                dst[d] = g;
                dst[d + 1] = g;
                dst[d + 2] = g;
                dst[d + 3] = a as u8;
            }
        }
        png::ColorType::Grayscale => {
            for i in 0..pixels {
                let g = src[i];
                let d = i * 4;
                dst[d] = g;
                dst[d + 1] = g;
                dst[d + 2] = g;
                dst[d + 3] = 255;
            }
        }
        _ => return None,
    }
    Some(pm)
}

/// Trim a Japanese line cleanly at natural punctuation so bubbles stay concise (1-2 lines).
fn compact_jp_line(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .replace("\\n", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let chars: Vec<char> = cleaned.chars().collect();
    if chars.len() <= max_chars {
        return cleaned;
    }
    // Prefer ending cleanly at sentence punctuation within [14..=max_chars].
    let mut best_end: Option<usize> = None;
    for (idx, &ch) in chars.iter().enumerate().take(max_chars) {
        if matches!(ch, '。' | '！' | '？' | '!' | '?' | '☆' | '♡' | '♪') && idx >= 11 {
            best_end = Some(idx + 1);
        }
    }
    if let Some(end) = best_end {
        return chars[..end].iter().collect::<String>().trim().to_string();
    }
    let mut out: String = chars[..max_chars.saturating_sub(1)].iter().collect();
    out.push('…');
    out
}

/// Curate 3-4 crisp, charming lines per ★5 character (filtering out rambling story/NPC lore walls).
fn curate_lines(join_line: &str, evo_line: &str, home_lines: &[&str]) -> Vec<String> {
    const LORE_NPCS: [&str; 7] = [
        "アルク",
        "ステラ",
        "ライト",
        "シロ",
        "パルペブラ",
        "星見の街",
        "研修医",
    ];
    let mut candidates: Vec<(i32, String)> = Vec::new();
    let mut push_cand = |raw: &str, base_bonus: i32| {
        let s: String = raw
            .replace("\\n", " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let n = s.chars().count();
        if n < 6 {
            return;
        }
        let mut score = base_bonus;
        if (12..=42).contains(&n) {
            score += 30;
        } else if n <= 52 {
            score += 14;
        } else {
            score -= ((n as i32) - 48) / 2;
        }
        if s.chars().any(|c| matches!(c, '！' | '☆' | '♡' | '♪' | '？')) {
            score += 8;
        }
        if LORE_NPCS.iter().any(|npc| s.contains(npc)) {
            score -= 22;
        }
        let crisp = compact_jp_line(&s, 44);
        if !candidates.iter().any(|(_, prev)| prev == &crisp) {
            candidates.push((score, crisp));
        }
    };

    push_cand(join_line, 18);
    for h in home_lines {
        push_cand(h, 6);
    }
    push_cand(evo_line, 10);

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().take(4).map(|(_, s)| s).collect()
}

impl AssetStore {
    pub fn load(assets_dir: &Path) -> Result<Self, String> {
        let tsv_path = assets_dir.join("catalog.tsv");
        let raw = fs::read_to_string(&tsv_path)
            .map_err(|e| format!("Failed to read {}: {e}", tsv_path.display()))?;
        let mut chars = Vec::new();
        for (li, line) in raw.lines().enumerate() {
            if li == 0 && line.starts_with("id\t") {
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 12 {
                continue;
            }
            let join_s = cols.get(12).copied().unwrap_or("");
            let evo_s = cols.get(13).copied().unwrap_or("");
            let homes: Vec<&str> = cols
                .get(14)
                .map(|s| s.split('|').filter(|p| !p.trim().is_empty()).collect())
                .unwrap_or_default();
            let curated_lines = curate_lines(join_s, evo_s, &homes);
            chars.push(CharMeta {
                devname: cols[1].to_string(),
                name_jp: cols[2].to_string(),
                title_jp: cols[3].to_string(),
                elem: Element::from_i32(cols[4].parse().unwrap_or(0)),
                has_special: cols[6] != "0",
                curated_lines,
            });
        }
        if chars.is_empty() {
            return Err("Catalog is empty".into());
        }
        let thumbs = load_png_pixmap(&assets_dir.join("thumbs.png"));
        Ok(Self {
            assets_dir: assets_dir.to_path_buf(),
            chars,
            thumbs,
            active_sprite: UnitSprite::default(),
            active_vfx: None,
        })
    }

    pub fn ensure_unit(&mut self, char_idx: usize) -> bool {
        if char_idx >= self.chars.len() {
            return false;
        }
        if self.active_sprite.loaded_idx == Some(char_idx) && self.active_sprite.std_pm.is_some() {
            return true;
        }
        let dev = self.chars[char_idx].devname.clone();
        let has_sp = self.chars[char_idx].has_special;
        let dir = self.assets_dir.join("chars").join(&dev);
        let Some(std_pm) = load_png_pixmap(&dir.join("std.png")) else {
            return false;
        };
        let sp_pm = if has_sp {
            load_png_pixmap(&dir.join("sp.png"))
        } else {
            None
        };

        let mut sp = UnitSprite {
            loaded_idx: Some(char_idx),
            unit_body_r: 8.3,
            std_pm: Some(std_pm),
            sp_pm,
            seqs: std::array::from_fn(|_| Sequence::default()),
        };

        let Ok(anim_txt) = fs::read_to_string(dir.join("anim.txt")) else {
            return false;
        };
        let mut cur: Option<usize> = None;
        for line in anim_txt.lines() {
            let tok: Vec<&str> = line.split_whitespace().collect();
            if tok.is_empty() {
                continue;
            }
            if tok[0] == "META" && tok.len() >= 3 {
                sp.unit_body_r = tok[1].parse().unwrap_or(8.3);
            } else if tok[0] == "SEQ" && tok.len() >= 4 {
                cur = UNIT_SEQ_NAMES.iter().position(|&n| n == tok[1]);
                if let Some(ci) = cur {
                    sp.seqs[ci].kind = match tok[2] {
                        "once" => SeqKind::Once,
                        "pass" => SeqKind::Pass,
                        _ => SeqKind::Loop,
                    };
                }
            } else if let Some(ci) = cur {
                if tok.len() >= 9 {
                    let raw_hold = tok[8].parse::<i32>().unwrap_or(1).max(1);
                    // Trim mobile cut-in freeze holds (e.g. 30-tick end pause in special_pose)
                    // so specials flow back to idle smoothly without stalling.
                    let hold = if ci == UnitSeq::SpecialPose as usize {
                        raw_hold.min(6)
                    } else if ci == UnitSeq::SpecialLand as usize {
                        raw_hold.min(8)
                    } else {
                        raw_hold
                    };
                    sp.seqs[ci].frames.push(Frame {
                        sheet: tok[0].parse().unwrap_or(0),
                        x: tok[1].parse().unwrap_or(0),
                        y: tok[2].parse().unwrap_or(0),
                        w: tok[3].parse().unwrap_or(0),
                        h: tok[4].parse().unwrap_or(0),
                        ox: tok[5].parse().unwrap_or(0),
                        oy: tok[6].parse().unwrap_or(0),
                        rot: tok[7] != "0",
                        hold_ticks: hold,
                    });
                    sp.seqs[ci].total_ticks += hold;
                }
            }
        }
        self.active_sprite = sp;
        true
    }

    pub fn ensure_vfx(&mut self, char_idx: usize) -> Option<&VfxAsset> {
        if self.active_vfx.as_ref().map(|(i, _)| *i) != Some(char_idx) {
            let dev = self.chars.get(char_idx)?.devname.clone();
            let dir = self.assets_dir.join("chars").join(&dev);
            let loaded = VfxAsset::load(&dir)?;
            self.active_vfx = Some((char_idx, loaded));
        }
        self.active_vfx.as_ref().map(|(_, v)| v)
    }

    pub fn active_vfx_for(&self, char_idx: usize) -> Option<&VfxAsset> {
        self.active_vfx
            .as_ref()
            .filter(|(i, _)| *i == char_idx)
            .map(|(_, v)| v)
    }

    pub fn find_by_dev(&self, dev: &str) -> Option<usize> {
        self.chars.iter().position(|c| c.devname == dev)
    }

    pub fn filter(&self, elem_filter: i32, favs: &[bool], query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut out = Vec::new();
        for (i, c) in self.chars.iter().enumerate() {
            if elem_filter == -2 {
                if !favs.get(i).copied().unwrap_or(false) {
                    continue;
                }
            } else if elem_filter >= 0 && (c.elem as i32) != elem_filter {
                continue;
            }
            if !q.is_empty() {
                let hit = c.name_jp.to_lowercase().contains(&q)
                    || c.devname.to_lowercase().contains(&q)
                    || c.title_jp.to_lowercase().contains(&q);
                if !hit {
                    continue;
                }
            }
            out.push(i);
        }
        out
    }
}
