use crate::assets::{AssetStore, Element, SkillShape, UnitSeq};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveMode {
    Edge,
    Free,
    Pinball,
}

impl Default for MoveMode {
    fn default() -> Self {
        Self::Edge
    }
}

impl MoveMode {
    pub fn next(self) -> Self {
        match self {
            Self::Edge => Self::Free,
            Self::Free => Self::Pinball,
            Self::Pinball => Self::Edge,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Edge => Self::Pinball,
            Self::Free => Self::Edge,
            Self::Pinball => Self::Free,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetPhase {
    Idle,
    Stroll,
    Nap,
    HappyHop,
    LookAround,
    DragMove,
    DragAim,
    PinballBounce,
    SkillReady,
    SpecialLand,
    SpecialPose,
    Cheer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxKind {
    Spark,
    Star,
    Orb,
    FireEmber,
    WaterDrop,
    ThunderBolt,
    WindLeaf,
    LightCross,
    DarkMoon,
    HealPlus,
    BuffArrow,
    SleepZ,
    Heart,
    MusicNote,
    Question,
    Exclaim,
}

pub fn elem_fx_kind(elem: Element) -> FxKind {
    match elem {
        Element::Fire => FxKind::FireEmber,
        Element::Water => FxKind::WaterDrop,
        Element::Thunder => FxKind::ThunderBolt,
        Element::Wind => FxKind::WindLeaf,
        Element::Light => FxKind::LightCross,
        Element::Dark => FxKind::DarkMoon,
    }
}

#[derive(Debug, Clone)]
pub struct PetUnit {
    pub char_idx: usize,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing_left: bool,
    pub bounce_count: u32,
    pub phase: PetPhase,
    pub phase_t: f32,
    pub ai_timer: f32,
    pub stroll_vx: f32,
    pub stroll_vy: f32,
    pub squash_t: f32,
    pub trail_cd: f32,
    pub home_cursor: usize,
    pub apex_skill_armed: bool,
    pub resume_pinball_after_skill: bool,
    pub resume_pinball_vx: f32,
}

impl Default for PetUnit {
    fn default() -> Self {
        Self {
            char_idx: 0,
            x: 300.0,
            y: 220.0,
            vx: 0.0,
            vy: 0.0,
            facing_left: false,
            bounce_count: 0,
            phase: PetPhase::Idle,
            phase_t: 0.0,
            ai_timer: 3.5,
            stroll_vx: 80.0,
            stroll_vy: 0.0,
            squash_t: 0.0,
            trail_cd: 0.0,
            home_cursor: 0,
            apex_skill_armed: false,
            resume_pinball_after_skill: false,
            resume_pinball_vx: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub kind: FxKind,
    pub elem: Element,
    pub accent: bool,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub grav: f32,
    pub swirl: f32,
    pub life: f32,
    pub max_life: f32,
    pub px: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct SkillRing {
    pub elem: Element,
    pub shape: SkillShape,
    pub layer: u8, // 0 = primary motif, 1 = secondary echo / lock-flash / inner wave
    pub facing_left: bool,
    pub x: f32,
    pub y: f32,
    pub t: f32,
    pub max_t: f32,
    pub start_r: f32,
    pub max_r: f32,
}

#[derive(Debug, Clone, Default)]
pub struct SpeechBubble {
    pub text: String,
    pub elem: Option<Element>,
    pub t: f32,
    pub max_t: f32,
}

pub const SPRITE_SCALE: f32 = 3.0;
pub const AUTO_ROTATE_INTERVAL: f32 = 300.0;

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct SavedState {
    char_dev: String,
    #[serde(default)]
    auto_rotate: bool,
    #[serde(default = "default_true")]
    auto_skill: bool,
    #[serde(default)]
    move_mode: MoveMode,
    #[serde(default)]
    favs: Vec<String>,
}

pub struct PetEngine {
    pub stage_w: f32,
    pub stage_h: f32,
    pub auto_roam: bool,
    pub move_mode: MoveMode,
    pub auto_rotate: bool,
    pub auto_skill: bool,
    pub rotate_timer: f32,
    pub rotate_filter: i32,
    pub fullscreen_mode: bool,
    pub theme_dark: bool,

    pub unit: PetUnit,
    pub particles: Vec<Particle>,
    pub skill_rings: Vec<SkillRing>,
    pub speech: SpeechBubble,
    pub favs: Vec<bool>,

    pub drag_active: bool,
    pub drag_origin: (f32, f32),
    pub drag_curr: (f32, f32),
    pub drag_grab_offset: (f32, f32),

    pub clock_t: f32,
    pub idle_chatter_t: f32,
    pub hover_pet_t: f32,
    pub pet_heart_cd: f32,
    rng: u64,
}

impl PetEngine {
    pub fn new(assets: &AssetStore, stage_w: f32, stage_h: f32) -> Self {
        let mut g = Self {
            stage_w: stage_w.max(280.0),
            stage_h: stage_h.max(260.0),
            auto_roam: true,
            move_mode: MoveMode::Edge,
            auto_rotate: false,
            auto_skill: true,
            rotate_timer: AUTO_ROTATE_INTERVAL,
            rotate_filter: -1,
            fullscreen_mode: true,
            theme_dark: true,
            unit: PetUnit::default(),
            particles: Vec::new(),
            skill_rings: Vec::new(),
            speech: SpeechBubble::default(),
            favs: vec![false; assets.chars.len()],
            drag_active: false,
            drag_origin: (0.0, 0.0),
            drag_curr: (0.0, 0.0),
            drag_grab_offset: (0.0, 0.0),
            clock_t: 0.0,
            idle_chatter_t: 24.0,
            hover_pet_t: 0.0,
            pet_heart_cd: 0.0,
            rng: 0x9e37_79b9_7f4a_7c15,
        };
        let idx = assets.find_by_dev("clarisse").unwrap_or(0);
        g.unit.char_idx = idx;
        g.unit.x = g.stage_w * 0.72;
        g.unit.y = g.floor_y();
        g.speak_line(assets, true);
        g
    }

    pub fn floor_y(&self) -> f32 {
        self.stage_h - 62.0
    }

    pub fn top_roam_y(&self) -> f32 {
        // Keep clear of desktop top bar (~49px) so the pet never blocks it.
        84.0f32.min(self.floor_y())
    }

    pub fn shadow_y(&self) -> f32 {
        if self.unit.phase == PetPhase::PinballBounce || self.unit.resume_pinball_after_skill {
            self.floor_y()
        } else {
            self.unit.y
        }
    }

    pub fn seq_for_unit(u: &PetUnit) -> UnitSeq {
        match u.phase {
            PetPhase::Stroll => UnitSeq::WalkFront,
            PetPhase::SkillReady => UnitSeq::SkillReady,
            PetPhase::SpecialLand => UnitSeq::SpecialLand,
            PetPhase::SpecialPose => UnitSeq::SpecialPose,
            PetPhase::Cheer | PetPhase::HappyHop => UnitSeq::Kachidoki,
            _ => UnitSeq::Neutral,
        }
    }

    pub fn set_stage_size(&mut self, w: f32, h: f32) {
        let old_fl = self.floor_y();
        self.stage_w = w.max(280.0);
        self.stage_h = h.max(260.0);
        let new_fl = self.floor_y();
        self.unit.x = self.unit.x.clamp(56.0, self.stage_w - 56.0);
        if (self.unit.y - old_fl).abs() < 8.0 {
            self.unit.y = new_fl;
        } else {
            self.unit.y = self.unit.y.clamp(self.top_roam_y(), new_fl);
        }
    }

    fn rand_u32(&mut self) -> u32 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.rng >> 32) as u32
    }

    fn randf(&mut self, lo: f32, hi: f32) -> f32 {
        let u = (self.rand_u32() as f32) / (u32::MAX as f32);
        lo + (hi - lo) * u
    }

    fn idle_rest_secs(&mut self) -> f32 {
        match self.move_mode {
            MoveMode::Edge => self.randf(8.5, 16.0),
            MoveMode::Free => self.randf(5.5, 12.0),
            MoveMode::Pinball => self.randf(2.2, 4.6),
        }
    }

    /// Snap the character cleanly onto the nearest desktop edge (bottom, left, or right).
    fn snap_to_nearest_edge(&mut self) {
        let fl_y = self.floor_y();
        let top_y = self.top_roam_y();
        let left_x = 48.0f32;
        let right_x = (self.stage_w - 48.0).max(left_x);
        let d_bottom = (fl_y - self.unit.y).abs();
        let d_left = (self.unit.x - left_x).abs();
        let d_right = (right_x - self.unit.x).abs();
        if d_left < d_bottom && d_left <= d_right && d_left <= 140.0 {
            self.unit.x = left_x;
            self.unit.y = self.unit.y.clamp(top_y, fl_y);
            self.unit.facing_left = false;
        } else if d_right < d_bottom && d_right < d_left && d_right <= 140.0 {
            self.unit.x = right_x;
            self.unit.y = self.unit.y.clamp(top_y, fl_y);
            self.unit.facing_left = true;
        } else {
            self.unit.y = fl_y;
            self.unit.x = self.unit.x.clamp(56.0, (self.stage_w - 56.0).max(56.0));
        }
    }

    pub fn set_move_mode(&mut self, mode: MoveMode) {
        self.move_mode = mode;
        match mode {
            MoveMode::Edge => {
                if matches!(self.unit.phase, PetPhase::Idle | PetPhase::Stroll) {
                    self.snap_to_nearest_edge();
                    self.unit.phase = PetPhase::Idle;
                    self.unit.phase_t = 0.0;
                    self.unit.squash_t = 0.6;
                    self.unit.ai_timer = self.randf(5.0, 9.0);
                }
            }
            MoveMode::Free => {
                if self.unit.phase == PetPhase::Idle {
                    self.unit.ai_timer = self.unit.ai_timer.min(1.6);
                }
            }
            MoveMode::Pinball => {
                if matches!(self.unit.phase, PetPhase::Idle | PetPhase::Stroll | PetPhase::Nap) {
                    self.unit.phase = PetPhase::Idle;
                    self.unit.phase_t = 0.0;
                    self.unit.ai_timer = 0.45;
                }
            }
        }
    }

    pub fn cycle_move_mode(&mut self, forward: bool) {
        let next = if forward {
            self.move_mode.next()
        } else {
            self.move_mode.prev()
        };
        self.set_move_mode(next);
    }

    fn spawn_fx(
        &mut self,
        x: f32,
        y: f32,
        count: usize,
        kind: FxKind,
        elem: Element,
        accent: bool,
        boost: f32,
    ) {
        self.spawn_fx_arc(x, y, count, kind, elem, accent, boost, 0.0, std::f32::consts::TAU);
    }

    fn spawn_fx_arc(
        &mut self,
        x: f32,
        y: f32,
        count: usize,
        kind: FxKind,
        elem: Element,
        accent: bool,
        boost: f32,
        ang_lo: f32,
        ang_hi: f32,
    ) {
        let (spd_mul, vy_bias, grav, swirl, life_lo, life_hi, px) = match kind {
            FxKind::FireEmber => (0.95, -46.0, -110.0, 0.0, 0.42, 0.78, 2.0),
            FxKind::WaterDrop => (0.92, -52.0, 125.0, 0.0, 0.48, 0.82, 2.0),
            FxKind::ThunderBolt => (1.38, 0.0, 0.0, 0.0, 0.26, 0.46, 2.0),
            FxKind::WindLeaf => (1.02, -24.0, -16.0, 3.0, 0.56, 0.94, 2.0),
            FxKind::LightCross => (0.85, -22.0, -18.0, 0.0, 0.50, 0.88, 1.5),
            FxKind::DarkMoon => (0.86, -18.0, -36.0, -1.35, 0.54, 0.92, 2.0),
            FxKind::HealPlus => (0.52, -48.0, -44.0, 0.0, 0.58, 0.94, 1.5),
            FxKind::BuffArrow => (0.36, -86.0, -56.0, 0.0, 0.50, 0.86, 2.0),
            FxKind::SleepZ => (0.20, -24.0, -8.0, 0.0, 1.25, 1.65, 1.8),
            FxKind::Heart => (0.30, -34.0, -16.0, 0.0, 0.85, 1.15, 1.8),
            FxKind::MusicNote => (0.40, -38.0, -12.0, 0.65, 0.85, 1.25, 1.8),
            FxKind::Question => (0.12, -20.0, -4.0, 0.0, 0.95, 1.25, 1.8),
            FxKind::Exclaim => (0.14, -56.0, 52.0, 0.0, 0.62, 0.78, 2.0),
            FxKind::Orb => {
                let g = if matches!(elem, Element::Water | Element::Dark) {
                    -24.0
                } else {
                    42.0
                };
                (0.75, -18.0, g, 0.0, 0.42, 0.76, 1.5)
            }
            FxKind::Spark | FxKind::Star => (1.0, -34.0, 78.0, 0.0, 0.40, 0.78, 2.0),
        };
        let is_directional = (ang_hi - ang_lo) < std::f32::consts::TAU - 0.01;
        for _ in 0..count {
            if self.particles.len() >= 72 {
                self.particles.remove(0);
            }
            let ang = self.randf(ang_lo, ang_hi);
            let spd = self.randf(28.0, 94.0) * boost * spd_mul;
            let max_life = self.randf(life_lo, life_hi);
            let is_emote = matches!(
                kind,
                FxKind::SleepZ
                    | FxKind::Heart
                    | FxKind::MusicNote
                    | FxKind::Question
                    | FxKind::Exclaim
            );
            let (dx, dy, vx, vy) = if is_emote {
                // Float emotes cleanly beside/above the character's head without obscuring their face.
                let ex = if kind == FxKind::SleepZ {
                    self.randf(12.0, 20.0)
                } else {
                    self.randf(-16.0, 16.0)
                };
                let ey = self.randf(-6.0, 2.0);
                let evx = if kind == FxKind::SleepZ {
                    self.randf(10.0, 18.0)
                } else if kind == FxKind::MusicNote {
                    self.randf(-22.0, 22.0)
                } else {
                    self.randf(-8.0, 8.0)
                };
                (ex, ey, evx, vy_bias)
            } else {
                // Spawn skill bursts slightly outside the sprite core so pixel faces stay unobstructed.
                let r0 = if boost >= 0.85 {
                    self.randf(16.0, 26.0)
                } else {
                    self.randf(4.0, 12.0)
                };
                let dx = ang.cos() * r0;
                let dy = ang.sin() * r0;
                let (vx, vy) = if matches!(kind, FxKind::BuffArrow | FxKind::HealPlus) {
                    (ang.cos() * spd * 0.55, vy_bias - self.randf(0.0, 28.0))
                } else if is_directional {
                    (ang.cos() * spd * 1.18, ang.sin() * spd * 1.18 + vy_bias * 0.35)
                } else {
                    (ang.cos() * spd, ang.sin() * spd + vy_bias)
                };
                (dx, dy, vx, vy)
            };
            self.particles.push(Particle {
                kind,
                elem,
                accent,
                x: x + dx,
                y: y + dy,
                vx,
                vy,
                grav,
                swirl,
                life: max_life,
                max_life,
                px,
            });
        }
    }

    fn spawn_emote(&mut self, assets: &AssetStore, kind: FxKind, y_off: f32) {
        let elem = assets
            .chars
            .get(self.unit.char_idx)
            .map(|m| m.elem)
            .unwrap_or(Element::Fire);
        let (ux, uy) = (self.unit.x, self.unit.y - y_off);
        self.spawn_fx(ux, uy, 1, kind, elem, true, 0.5);
    }

    fn wake_from_nap(&mut self, assets: &AssetStore) {
        if self.unit.phase == PetPhase::Nap {
            self.unit.squash_t = 0.9;
            self.spawn_emote(assets, FxKind::Exclaim, 54.0);
        }
    }

    pub fn hit_unit(&self, px: f32, py: f32) -> bool {
        let r = 26.0 * (SPRITE_SCALE / 3.0) + 12.0;
        let cy = self.unit.y - 18.0 * (SPRITE_SCALE / 3.0);
        (px - self.unit.x).hypot(py - cy) <= r
    }

    /// Gentle mouse curiosity: when idle and hovered nearby, glance toward the pointer.
    pub fn glance_at(&mut self, px: f32) {
        if self.unit.phase == PetPhase::Idle && (px - self.unit.x).abs() > 18.0 {
            self.unit.facing_left = px < self.unit.x;
        }
    }

    pub fn speak_line(&mut self, assets: &AssetStore, first_only: bool) {
        // Never overlap dialogue with an active special, skill cast, or nap.
        if matches!(
            self.unit.phase,
            PetPhase::SpecialLand | PetPhase::SpecialPose | PetPhase::SkillReady | PetPhase::Nap
        ) {
            return;
        }
        let Some(m) = assets.chars.get(self.unit.char_idx) else {
            return;
        };
        if m.curated_lines.is_empty() {
            return;
        }
        let idx = if first_only {
            0
        } else {
            let cur = self.unit.home_cursor % m.curated_lines.len();
            self.unit.home_cursor = (cur + 1) % m.curated_lines.len();
            cur
        };
        self.speech = SpeechBubble {
            text: m.curated_lines[idx].clone(),
            elem: Some(m.elem),
            t: 4.5,
            max_t: 4.5,
        };
    }

    pub fn poke_unit(&mut self, assets: &AssetStore) {
        let was_napping = self.unit.phase == PetPhase::Nap;
        match self.unit.phase {
            PetPhase::SpecialLand | PetPhase::SpecialPose => return,
            PetPhase::PinballBounce => {
                self.unit.vy = -self.randf(420.0, 560.0);
                self.unit.vx += self.randf(-160.0, 160.0);
            }
            _ => {
                self.unit.phase = PetPhase::Cheer;
                self.unit.phase_t = 0.0;
                self.unit.ai_timer = 1.25;
            }
        }
        self.unit.squash_t = 1.0;
        let (ux, uy, ci) = (self.unit.x, self.unit.y, self.unit.char_idx);
        if let Some(m) = assets.chars.get(ci) {
            self.spawn_fx(ux, uy - 34.0, 5, elem_fx_kind(m.elem), m.elem, false, 0.75);
        }
        self.spawn_emote(
            assets,
            if was_napping {
                FxKind::Exclaim
            } else {
                FxKind::Heart
            },
            54.0,
        );
        self.speak_line(assets, false);
    }

    pub fn launch_unit(&mut self, assets: &AssetStore, vx: f32, vy: f32) {
        if matches!(self.unit.phase, PetPhase::SpecialLand | PetPhase::SpecialPose) {
            return;
        }
        self.wake_from_nap(assets);
        self.unit.vx = vx.clamp(-860.0, 860.0);
        self.unit.vy = vy.clamp(-860.0, 860.0);
        self.unit.phase = PetPhase::PinballBounce;
        self.unit.phase_t = 0.0;
        self.unit.bounce_count = 0;
        self.unit.squash_t = 1.0;
        self.unit.facing_left = self.unit.vx < 0.0;
        // Arm apex auto-skill on any clear upward arc.
        self.unit.apex_skill_armed = self.unit.vy < -150.0;
        self.unit.resume_pinball_after_skill = false;
        let (ux, uy, ci) = (self.unit.x, self.unit.y, self.unit.char_idx);
        if let Some(m) = assets.chars.get(ci) {
            self.spawn_fx(ux, uy - 20.0, 8, FxKind::Star, m.elem, false, 1.0);
        }
    }

    pub fn launch_random_pinball(&mut self, assets: &AssetStore) {
        let mut dir = if self.rand_u32() % 2 == 0 { 1.0 } else { -1.0 };
        if self.unit.x < self.stage_w * 0.22 {
            dir = 1.0;
        } else if self.unit.x > self.stage_w * 0.78 {
            dir = -1.0;
        }
        let vx = dir * self.randf(260.0, 520.0);
        let vy = -self.randf(460.0, 680.0);
        self.launch_unit(assets, vx, vy);
    }

    pub fn begin_drag_move(&mut self, px: f32, py: f32) {
        if matches!(self.unit.phase, PetPhase::SpecialLand | PetPhase::SpecialPose) {
            return;
        }
        if self.unit.phase == PetPhase::Nap {
            let (ux, uy) = (self.unit.x, self.unit.y - 54.0);
            self.spawn_fx(ux, uy, 1, FxKind::Exclaim, Element::Fire, true, 0.5);
        }
        self.drag_active = false;
        self.unit.resume_pinball_after_skill = false;
        self.unit.apex_skill_armed = false;
        self.drag_grab_offset = (self.unit.x - px, self.unit.y - py);
        self.unit.phase = PetPhase::DragMove;
        self.unit.phase_t = 0.0;
        self.unit.vx = 0.0;
        self.unit.vy = 0.0;
        self.unit.squash_t = 0.55;
    }

    pub fn update_drag_move(&mut self, px: f32, py: f32) {
        if self.unit.phase != PetPhase::DragMove {
            return;
        }
        let nx = (px + self.drag_grab_offset.0).clamp(48.0, (self.stage_w - 48.0).max(48.0));
        let top_y = self.top_roam_y();
        let ny = (py + self.drag_grab_offset.1).clamp(top_y, self.floor_y().max(top_y));
        let dx = nx - self.unit.x;
        if dx.abs() > 1.5 {
            self.unit.facing_left = dx < 0.0;
        }
        self.unit.x = nx;
        self.unit.y = ny;
    }

    pub fn end_drag_move(&mut self) {
        if self.unit.phase != PetPhase::DragMove {
            return;
        }
        self.unit.phase = PetPhase::Idle;
        self.unit.phase_t = 0.0;
        self.unit.vx = 0.0;
        self.unit.vy = 0.0;
        self.unit.squash_t = 0.75;
        if self.move_mode == MoveMode::Edge {
            self.snap_to_nearest_edge();
        }
        // Rest calmly where the user placed the pet before resuming movement.
        self.unit.ai_timer = self.randf(9.0, 14.0);
    }

    pub fn begin_drag_aim(&mut self, px: f32, py: f32) {
        if matches!(self.unit.phase, PetPhase::SpecialLand | PetPhase::SpecialPose) {
            return;
        }
        self.drag_active = true;
        self.unit.resume_pinball_after_skill = false;
        self.unit.apex_skill_armed = false;
        self.drag_origin = (self.unit.x, self.unit.y - 18.0);
        self.drag_curr = (px, py);
        self.unit.phase = PetPhase::DragAim;
        self.unit.vx = 0.0;
        self.unit.vy = 0.0;
    }

    pub fn update_drag_aim(&mut self, px: f32, py: f32) {
        if !self.drag_active {
            return;
        }
        self.drag_curr = (px, py);
        let dx = self.drag_origin.0 - px;
        if dx.abs() > 4.0 {
            self.unit.facing_left = dx < 0.0;
        }
    }

    pub fn release_drag_aim(&mut self, assets: &AssetStore) {
        if !self.drag_active {
            return;
        }
        self.drag_active = false;
        let dx = self.drag_origin.0 - self.drag_curr.0;
        let dy = self.drag_origin.1 - self.drag_curr.1;
        let pull = dx.hypot(dy);
        if pull < 10.0 {
            self.unit.phase = PetPhase::Idle;
            self.unit.phase_t = 0.0;
            return;
        }
        let power = (pull * 7.6).min(820.0);
        self.launch_unit(assets, (dx / pull) * power, (dy / pull) * power);
    }

    pub fn play_special(&mut self, assets: &AssetStore) -> bool {
        if matches!(self.unit.phase, PetPhase::SpecialLand | PetPhase::SpecialPose) {
            return false;
        }
        let ci = self.unit.char_idx;
        let Some(m) = assets.chars.get(ci) else {
            return false;
        };
        let fl = self.floor_y();
        self.unit.phase = if m.has_special {
            PetPhase::SpecialLand
        } else {
            PetPhase::SkillReady
        };
        self.unit.phase_t = 0.0;
        self.unit.vx = 0.0;
        self.unit.vy = 0.0;
        self.unit.x = self.unit.x.clamp(128.0, self.stage_w - 128.0);
        self.unit.y = self.unit.y.clamp(152.0, fl);
        let (ux, uy) = (self.unit.x, self.unit.y);

        // Clear any active dialogue so special animations stay clean.
        self.speech.t = 0.0;
        self.speech.text.clear();
        self.unit.resume_pinball_after_skill = false;
        self.unit.apex_skill_armed = false;

        self.spawn_fx(ux, uy - 36.0, 10, elem_fx_kind(m.elem), m.elem, false, 1.15);
        self.spawn_fx(ux, uy - 42.0, 6, FxKind::Star, m.elem, true, 1.05);
        true
    }

    pub fn play_active_skill(&mut self, assets: &AssetStore, mid_air_resume_vx: Option<f32>) -> bool {
        if matches!(self.unit.phase, PetPhase::SpecialLand | PetPhase::SpecialPose) {
            return false;
        }
        let top_y = self.top_roam_y();
        let fl_y = self.floor_y();
        self.unit.phase = PetPhase::SkillReady;
        self.unit.phase_t = 0.0;
        self.unit.vx = 0.0;
        self.unit.vy = 0.0;
        self.unit.apex_skill_armed = false;
        if let Some(rvx) = mid_air_resume_vx {
            self.unit.resume_pinball_after_skill = true;
            self.unit.resume_pinball_vx = rvx;
        } else {
            self.unit.resume_pinball_after_skill = false;
            self.unit.y = self.unit.y.clamp(top_y, fl_y);
        }
        self.speech.t = 0.0;
        self.speech.text.clear();
        self.unit.squash_t = 0.9;

        let (ux, uy, ci, fl) = (
            self.unit.x,
            self.unit.y,
            self.unit.char_idx,
            self.unit.facing_left,
        );
        if let Some(m) = assets.chars.get(ci) {
            let elem = m.elem;
            let shape = m.skill_shape;
            let glyph = elem_fx_kind(elem);
            let cy = uy - 24.0;
            // 6 Elements x 6 Original Skill Archetypes = 36 distinct crisp pure-pixel choreographies.
            match shape {
                SkillShape::Burst => match elem {
                    Element::Fire => {
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 0,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.44,
                            start_r: 14.0,
                            max_r: 76.0,
                        });
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 1,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.30,
                            start_r: 8.0,
                            max_r: 48.0,
                        });
                        self.spawn_fx(ux, cy, 11, glyph, elem, false, 1.12);
                        self.spawn_fx(ux, cy - 4.0, 6, FxKind::Spark, elem, true, 1.02);
                    }
                    Element::Water => {
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 0,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.50,
                            start_r: 14.0,
                            max_r: 78.0,
                        });
                        self.spawn_fx(ux, cy, 10, glyph, elem, false, 1.04);
                        self.spawn_fx(ux, cy - 2.0, 8, FxKind::Orb, elem, true, 0.86);
                    }
                    Element::Thunder => {
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 0,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.38,
                            start_r: 16.0,
                            max_r: 78.0,
                        });
                        self.spawn_fx(ux, cy, 12, glyph, elem, false, 1.16);
                        self.spawn_fx(ux, cy, 6, FxKind::Spark, elem, true, 1.22);
                    }
                    Element::Wind => {
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 0,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.46,
                            start_r: 16.0,
                            max_r: 78.0,
                        });
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 1,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.38,
                            start_r: 10.0,
                            max_r: 52.0,
                        });
                        self.spawn_fx(ux, cy, 12, glyph, elem, false, 1.08);
                        self.spawn_fx(ux, cy, 6, FxKind::Spark, elem, true, 0.94);
                    }
                    Element::Light => {
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 0,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.48,
                            start_r: 14.0,
                            max_r: 76.0,
                        });
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 1,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.34,
                            start_r: 8.0,
                            max_r: 46.0,
                        });
                        self.spawn_fx(ux, cy, 10, glyph, elem, false, 1.0);
                        self.spawn_fx(ux, cy - 4.0, 7, FxKind::Star, elem, true, 0.94);
                    }
                    Element::Dark => {
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 0,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.48,
                            start_r: 16.0,
                            max_r: 82.0,
                        });
                        self.skill_rings.push(SkillRing {
                            elem,
                            shape,
                            layer: 1,
                            facing_left: fl,
                            x: ux,
                            y: cy,
                            t: 0.0,
                            max_t: 0.36,
                            start_r: 10.0,
                            max_r: 50.0,
                        });
                        self.spawn_fx(ux, cy, 10, glyph, elem, false, 1.05);
                        self.spawn_fx(ux, cy, 7, FxKind::Orb, elem, true, 0.92);
                    }
                },
                SkillShape::Front => {
                    let base_a = if fl { std::f32::consts::PI } else { 0.0 };
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 0,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.44,
                        start_r: 16.0,
                        max_r: 78.0,
                    });
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 1,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.32,
                        start_r: 10.0,
                        max_r: 52.0,
                    });
                    self.spawn_fx_arc(
                        ux,
                        cy,
                        11,
                        glyph,
                        elem,
                        false,
                        1.18,
                        base_a - 0.85,
                        base_a + 0.85,
                    );
                    self.spawn_fx_arc(
                        ux,
                        cy,
                        6,
                        FxKind::Spark,
                        elem,
                        true,
                        1.10,
                        base_a - 0.65,
                        base_a + 0.65,
                    );
                }
                SkillShape::Target => {
                    // Contracting 4-corner lock-on reticle; lock-confirmed diamond fires at t = 0.18s.
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 0,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.42,
                        start_r: 76.0,
                        max_r: 42.0,
                    });
                    self.spawn_fx(ux, cy, 8, glyph, elem, false, 0.96);
                    self.spawn_fx(ux, cy, 5, FxKind::Spark, elem, true, 1.05);
                }
                SkillShape::Heal => {
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 0,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.56,
                        start_r: 18.0,
                        max_r: 68.0,
                    });
                    self.spawn_fx(ux, cy + 4.0, 8, FxKind::HealPlus, elem, true, 0.92);
                    self.spawn_fx(ux, cy, 8, glyph, elem, false, 0.88);
                }
                SkillShape::Orbit => {
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 0,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.66,
                        start_r: 26.0,
                        max_r: 58.0,
                    });
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 1,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.54,
                        start_r: 14.0,
                        max_r: 40.0,
                    });
                    self.spawn_fx(ux, cy, 9, glyph, elem, false, 0.98);
                    self.spawn_fx(ux, cy, 6, FxKind::Orb, elem, true, 0.90);
                }
                SkillShape::Buff => {
                    self.skill_rings.push(SkillRing {
                        elem,
                        shape,
                        layer: 0,
                        facing_left: fl,
                        x: ux,
                        y: cy,
                        t: 0.0,
                        max_t: 0.54,
                        start_r: 32.0,
                        max_r: 52.0,
                    });
                    self.spawn_fx(ux, cy + 8.0, 9, FxKind::BuffArrow, elem, true, 0.94);
                    self.spawn_fx(ux, cy + 4.0, 7, glyph, elem, false, 0.90);
                }
            }
        }
        true
    }

    pub fn toggle_auto_skill(&mut self) {
        self.auto_skill = !self.auto_skill;
    }

    pub fn toggle_auto_rotate(&mut self) {
        self.auto_rotate = !self.auto_rotate;
        self.rotate_timer = AUTO_ROTATE_INTERVAL;
    }

    pub fn set_char(&mut self, assets: &AssetStore, char_idx: usize) {
        if assets.chars.is_empty() {
            return;
        }
        let idx = char_idx % assets.chars.len();
        let top_y = self.top_roam_y();
        let fl_y = self.floor_y();
        self.unit.char_idx = idx;
        self.unit.home_cursor = 0;
        self.rotate_timer = AUTO_ROTATE_INTERVAL;
        self.unit.resume_pinball_after_skill = false;
        self.unit.apex_skill_armed = false;
        self.unit.squash_t = 1.0;
        self.unit.phase = PetPhase::Cheer;
        self.unit.phase_t = 0.0;
        self.unit.ai_timer = 1.1;
        self.unit.y = self.unit.y.clamp(top_y, fl_y);
        self.unit.vx = 0.0;
        self.unit.vy = 0.0;
        let (ux, uy) = (self.unit.x, self.unit.y);
        if let Some(m) = assets.chars.get(idx) {
            self.spawn_fx(ux, uy - 30.0, 7, elem_fx_kind(m.elem), m.elem, false, 0.9);
        }
        self.speak_line(assets, true);
    }

    pub fn step_char(&mut self, assets: &AssetStore, delta: i32, filter: i32) {
        let mut list = assets.filter(filter, &self.favs, "");
        if list.is_empty() {
            list = assets.filter(-1, &self.favs, "");
        }
        if list.is_empty() {
            return;
        }
        let cur = self.unit.char_idx;
        let pos = list.iter().position(|&c| c == cur).unwrap_or(0) as i32;
        let n = list.len() as i32;
        let next = ((pos + delta) % n + n) as usize % list.len();
        self.set_char(assets, list[next]);
    }

    pub fn roll_random_char(&mut self, assets: &AssetStore, filter: i32) {
        let mut list = assets.filter(filter, &self.favs, "");
        if list.is_empty() {
            list = assets.filter(-1, &self.favs, "");
        }
        if list.is_empty() {
            return;
        }
        let mut pick = list[self.rand_u32() as usize % list.len()];
        if list.len() > 1 && pick == self.unit.char_idx {
            pick = list[self.rand_u32() as usize % list.len()];
        }
        self.set_char(assets, pick);
    }

    pub fn toggle_favorite(&mut self, char_idx: usize) {
        if let Some(f) = self.favs.get_mut(char_idx) {
            *f = !*f;
        }
    }

    /// Adaptive sleep cadence: 60 FPS for action/FX, 30 FPS for stroll/hop, 20 FPS for look-around,
    /// 15 FPS for cozy nap, and exact kernel sleep when calm idle.
    pub fn next_tick_delay(&self, hold_for_hover: bool) -> Duration {
        let speech_fading = self.speech.t > 0.0
            && (self.speech.t < 0.40 || (self.speech.max_t - self.speech.t) < 0.16);
        let active_fx = !self.skill_rings.is_empty()
            || self.drag_active
            || self.unit.squash_t > 0.0
            || speech_fading
            || !matches!(
                self.unit.phase,
                PetPhase::Idle | PetPhase::Stroll | PetPhase::Nap | PetPhase::HappyHop | PetPhase::LookAround
            );
        if active_fx {
            return Duration::from_millis(16);
        }
        if !self.particles.is_empty() {
            // Gentle idle emotes (SleepZ/Heart/MusicNote/Question) look smooth at 30 FPS without 60Hz cost.
            let fast_particles = self.particles.iter().any(|p| {
                !matches!(
                    p.kind,
                    FxKind::SleepZ | FxKind::Heart | FxKind::MusicNote | FxKind::Question
                )
            });
            return if fast_particles {
                Duration::from_millis(16)
            } else {
                Duration::from_millis(33)
            };
        }
        match self.unit.phase {
            PetPhase::Stroll | PetPhase::HappyHop => return Duration::from_millis(33),
            PetPhase::LookAround => return Duration::from_millis(50),
            PetPhase::Nap => return Duration::from_millis(66),
            _ => {}
        }
        // Calm idle: sleep until the earliest real timer (capped at 4s so live theme/power switches update).
        let mut wait_s = 4.0f32;
        if hold_for_hover && self.pet_heart_cd <= 0.0 && self.hover_pet_t < 1.2 {
            wait_s = wait_s.min((1.2 - self.hover_pet_t).max(0.05));
        }
        if self.auto_roam && !hold_for_hover {
            wait_s = wait_s.min(self.unit.ai_timer.max(0.05));
        }
        if self.speech.t > 0.40 {
            wait_s = wait_s.min((self.speech.t - 0.40).max(0.05));
        } else if self.auto_roam && self.speech.t <= 0.0 {
            wait_s = wait_s.min(self.idle_chatter_t.max(0.05));
        }
        if self.auto_rotate && !hold_for_hover {
            wait_s = wait_s.min(self.rotate_timer.max(0.05));
        }
        Duration::from_secs_f32(wait_s.clamp(0.05, 4.0))
    }

    /// Returns true if any visual state changed during this step (allows 0% idle CPU when false).
    /// When `hold_for_hover` is true, autonomous strolling pauses so the hover dock never runs away.
    pub fn step(&mut self, assets: &AssetStore, dt: f32, hold_for_hover: bool) -> bool {
        // Use wall_dt for real-time idle countdowns so multi-second kernel sleeps stay accurate.
        let wall_dt = dt.clamp(0.0, 10.0);
        let dt = dt.clamp(0.0, 0.07);
        self.clock_t += dt;
        self.pet_heart_cd = (self.pet_heart_cd - wall_dt).max(0.0);
        let mut visual_changed = !self.particles.is_empty()
            || !self.skill_rings.is_empty()
            || self.unit.phase != PetPhase::Idle
            || self.unit.squash_t > 0.0
            || self.drag_active;

        // Gentle petting affection: calmly hovering over an idle pet pops a single cute pixel heart.
        if hold_for_hover && self.unit.phase == PetPhase::Idle {
            self.hover_pet_t += wall_dt;
            if self.hover_pet_t >= 1.2 && self.pet_heart_cd <= 0.0 {
                self.pet_heart_cd = 9.0;
                self.unit.squash_t = 0.55;
                self.spawn_emote(assets, FxKind::Heart, 52.0);
                visual_changed = true;
            }
        } else if !hold_for_hover {
            self.hover_pet_t = 0.0;
        }

        self.skill_rings.retain_mut(|rg| {
            rg.t += dt;
            rg.t < rg.max_t
        });

        if self.speech.t > 0.0 {
            let was_fading = self.speech.t < 0.40
                || (self.speech.max_t - self.speech.t) < 0.16;
            let step_t = if was_fading { dt } else { wall_dt };
            self.speech.t = (self.speech.t - step_t).max(0.0);
            if self.speech.t == 0.0 {
                self.speech.text.clear();
                visual_changed = true;
            } else if was_fading || self.speech.t < 0.40 {
                visual_changed = true;
            }
        }
        if self.auto_roam {
            self.idle_chatter_t -= wall_dt;
            if self.idle_chatter_t <= 0.0 {
                self.idle_chatter_t = self.randf(36.0, 62.0);
                if self.speech.t <= 0.0
                    && matches!(self.unit.phase, PetPhase::Idle | PetPhase::Stroll)
                {
                    self.speak_line(assets, false);
                    visual_changed = true;
                }
            }
        }

        if self.auto_rotate {
            self.rotate_timer = (self.rotate_timer - wall_dt).max(0.0);
            if self.rotate_timer <= 0.0
                && !hold_for_hover
                && matches!(self.unit.phase, PetPhase::Idle | PetPhase::Stroll)
            {
                self.rotate_timer = AUTO_ROTATE_INTERVAL;
                let mut list = assets.filter(self.rotate_filter, &self.favs, "");
                if list.is_empty() {
                    list = assets.filter(-1, &self.favs, "");
                }
                if list.len() > 1 {
                    let pos = list
                        .iter()
                        .position(|&c| c == self.unit.char_idx)
                        .unwrap_or(0);
                    let next = list[(pos + 1) % list.len()];
                    if next != self.unit.char_idx {
                        self.set_char(assets, next);
                        visual_changed = true;
                    }
                }
            }
        }

        self.particles.retain_mut(|pt| {
            pt.life -= dt;
            if pt.life <= 0.0 {
                return false;
            }
            if pt.swirl != 0.0 {
                let a = pt.swirl * dt;
                let (sa, ca) = a.sin_cos();
                let (vx, vy) = (pt.vx, pt.vy);
                pt.vx = vx * ca - vy * sa;
                pt.vy = vx * sa + vy * ca;
            }
            pt.x += pt.vx * dt;
            pt.y += pt.vy * dt;
            pt.vy += pt.grav * dt;
            true
        });

        let fl_y = self.floor_y();
        let prev_phase_t = self.unit.phase_t;
        self.unit.phase_t += dt;
        self.unit.trail_cd = (self.unit.trail_cd - dt).max(0.0);
        self.unit.squash_t = (self.unit.squash_t - dt * 4.5).max(0.0);

        let ph = self.unit.phase;
        if ph == PetPhase::SkillReady {
            let (ux, uy, ci, fl) = (
                self.unit.x,
                self.unit.y - 24.0,
                self.unit.char_idx,
                self.unit.facing_left,
            );
            if prev_phase_t < 0.18 && self.unit.phase_t >= 0.18 {
                if let Some(m) = assets.chars.get(ci) {
                    let elem = m.elem;
                    let shape = m.skill_shape;
                    let glyph = elem_fx_kind(elem);
                    match shape {
                        SkillShape::Burst if elem == Element::Water => {
                            self.skill_rings.push(SkillRing {
                                elem,
                                shape,
                                layer: 1,
                                facing_left: fl,
                                x: ux,
                                y: uy,
                                t: 0.0,
                                max_t: 0.44,
                                start_r: 10.0,
                                max_r: 62.0,
                            });
                            self.spawn_fx(ux, uy, 4, FxKind::Orb, elem, true, 0.78);
                        }
                        SkillShape::Burst if elem == Element::Thunder => {
                            self.skill_rings.push(SkillRing {
                                elem,
                                shape,
                                layer: 1,
                                facing_left: fl,
                                x: ux,
                                y: uy,
                                t: 0.0,
                                max_t: 0.30,
                                start_r: 12.0,
                                max_r: 58.0,
                            });
                            self.spawn_fx(ux, uy, 5, FxKind::ThunderBolt, elem, true, 1.14);
                        }
                        SkillShape::Front => {
                            let base_a = if fl { std::f32::consts::PI } else { 0.0 };
                            self.spawn_fx_arc(
                                ux,
                                uy,
                                5,
                                glyph,
                                elem,
                                true,
                                1.12,
                                base_a - 0.75,
                                base_a + 0.75,
                            );
                        }
                        SkillShape::Target => {
                            self.skill_rings.push(SkillRing {
                                elem,
                                shape,
                                layer: 1,
                                facing_left: fl,
                                x: ux,
                                y: uy,
                                t: 0.0,
                                max_t: 0.34,
                                start_r: 22.0,
                                max_r: 64.0,
                            });
                            self.spawn_fx(ux, uy, 6, glyph, elem, true, 1.12);
                        }
                        SkillShape::Heal => {
                            self.skill_rings.push(SkillRing {
                                elem,
                                shape,
                                layer: 1,
                                facing_left: fl,
                                x: ux,
                                y: uy,
                                t: 0.0,
                                max_t: 0.46,
                                start_r: 12.0,
                                max_r: 54.0,
                            });
                            self.spawn_fx(ux, uy, 5, FxKind::HealPlus, elem, true, 0.88);
                        }
                        SkillShape::Buff => {
                            self.skill_rings.push(SkillRing {
                                elem,
                                shape,
                                layer: 1,
                                facing_left: fl,
                                x: ux,
                                y: uy,
                                t: 0.0,
                                max_t: 0.46,
                                start_r: 24.0,
                                max_r: 44.0,
                            });
                            self.spawn_fx(ux, uy + 4.0, 5, FxKind::BuffArrow, elem, true, 0.90);
                        }
                        _ => {
                            self.spawn_fx(ux, uy, 5, glyph, elem, true, 0.90);
                        }
                    }
                }
            } else if prev_phase_t < 0.44 && self.unit.phase_t >= 0.44 {
                if let Some(m) = assets.chars.get(ci) {
                    let kind = match m.skill_shape {
                        SkillShape::Heal => FxKind::HealPlus,
                        SkillShape::Buff => FxKind::BuffArrow,
                        _ => elem_fx_kind(m.elem),
                    };
                    self.spawn_fx(ux, uy, 4, kind, m.elem, false, 0.85);
                }
            }
        }
        if matches!(
            ph,
            PetPhase::SkillReady | PetPhase::SpecialLand | PetPhase::SpecialPose
        ) {
            let done = if assets.active_sprite.loaded_idx == Some(self.unit.char_idx) {
                let seq_id = Self::seq_for_unit(&self.unit) as usize;
                assets.active_sprite.seqs[seq_id].sample(self.unit.phase_t).1
            } else {
                self.unit.phase_t >= 0.55
            };
            if done {
                if ph == PetPhase::SpecialLand {
                    self.unit.phase = PetPhase::SpecialPose;
                    self.unit.phase_t = 0.0;
                } else if ph == PetPhase::SkillReady && self.unit.resume_pinball_after_skill {
                    self.unit.resume_pinball_after_skill = false;
                    self.unit.phase = PetPhase::PinballBounce;
                    self.unit.phase_t = 0.0;
                    self.unit.vx = self.unit.resume_pinball_vx;
                    self.unit.vy = 28.0;
                } else {
                    let wait = self.idle_rest_secs() * 0.7;
                    self.unit.phase = PetPhase::Idle;
                    self.unit.phase_t = 0.0;
                    self.unit.y = self.unit.y.clamp(self.top_roam_y(), fl_y);
                    self.unit.ai_timer = wait;
                }
            }
            return true;
        }

        if matches!(ph, PetPhase::DragAim | PetPhase::DragMove) {
            return true;
        }

        if ph == PetPhase::Nap {
            self.unit.ai_timer -= dt;
            // Drift a crisp pixel 'Z' up-right every ~1.25s while softly breathing.
            if prev_phase_t == 0.0
                || ((prev_phase_t / 1.25).floor() < (self.unit.phase_t / 1.25).floor())
            {
                self.spawn_emote(assets, FxKind::SleepZ, 50.0);
            }
            if self.unit.ai_timer <= 0.0 {
                let wait = self.idle_rest_secs();
                self.unit.phase = PetPhase::Idle;
                self.unit.phase_t = 0.0;
                self.unit.squash_t = 0.45;
                self.unit.ai_timer = wait;
            }
            return true;
        }

        if ph == PetPhase::HappyHop {
            self.unit.ai_timer -= dt;
            if prev_phase_t == 0.0
                || (prev_phase_t < 0.72 && self.unit.phase_t >= 0.72)
                || (prev_phase_t < 1.44 && self.unit.phase_t >= 1.44)
            {
                self.spawn_emote(assets, FxKind::MusicNote, 52.0);
            }
            if self.unit.ai_timer <= 0.0 {
                let wait = self.idle_rest_secs();
                self.unit.phase = PetPhase::Idle;
                self.unit.phase_t = 0.0;
                self.unit.ai_timer = wait;
            }
            return true;
        }

        if ph == PetPhase::LookAround {
            self.unit.ai_timer -= dt;
            if prev_phase_t < 0.65 && self.unit.phase_t >= 0.65 {
                self.unit.facing_left = !self.unit.facing_left;
            } else if prev_phase_t < 1.45 && self.unit.phase_t >= 1.45 {
                self.unit.facing_left = !self.unit.facing_left;
            }
            if self.unit.ai_timer <= 0.0 {
                let wait = self.idle_rest_secs();
                self.unit.phase = PetPhase::Idle;
                self.unit.phase_t = 0.0;
                self.unit.ai_timer = wait;
            }
            return true;
        }

        if ph == PetPhase::Cheer {
            self.unit.ai_timer -= dt;
            if self.unit.ai_timer <= 0.0 {
                let wait = self.idle_rest_secs() * 0.7;
                self.unit.phase = PetPhase::Idle;
                self.unit.phase_t = 0.0;
                self.unit.ai_timer = wait;
            }
            return true;
        }

        if ph == PetPhase::PinballBounce {
            let elem = assets
                .chars
                .get(self.unit.char_idx)
                .map(|m| m.elem)
                .unwrap_or(Element::Fire);
            let br = assets.active_sprite.unit_body_r * (SPRITE_SCALE * 0.78);

            let ceil_y = self.top_roam_y().max(112.0).min(fl_y);
            let u = &mut self.unit;
            let prev_vy = u.vy;
            u.vy += 420.0 * dt;
            u.vx *= 0.995f32.powf(dt * 60.0);
            u.x += u.vx * dt;
            u.y += u.vy * dt;
            if u.vx.abs() > 8.0 {
                u.facing_left = u.vx < 0.0;
            }

            let hit_natural_apex = prev_vy < 0.0 && u.vy >= 0.0 && (fl_y - u.y) >= 48.0;
            let hit_ceiling_apex = prev_vy < 0.0 && u.y < br + 44.0;
            let hit_apex = self.auto_skill
                && u.apex_skill_armed
                && (hit_natural_apex || hit_ceiling_apex);
            let apex_resume_vx = u.vx * 0.65;
            if hit_apex {
                u.apex_skill_armed = false;
                if hit_ceiling_apex {
                    u.y = ceil_y;
                }
                self.play_active_skill(assets, Some(apex_resume_vx));
                return true;
            }

            let spd = u.vx.hypot(u.vy);
            let trail_ready = u.trail_cd <= 0.0 && spd > 150.0;
            if trail_ready {
                u.trail_cd = 0.05;
            }
            let mut wall_hit: Option<(f32, f32)> = None;
            if u.x < br + 20.0 {
                u.x = br + 20.0;
                u.vx = u.vx.abs() * 0.86;
                u.bounce_count += 1;
                u.squash_t = 0.85;
                wall_hit = Some((u.x - br * 0.4, u.y - 14.0));
            } else if u.x > self.stage_w - br - 20.0 {
                u.x = self.stage_w - br - 20.0;
                u.vx = -u.vx.abs() * 0.86;
                u.bounce_count += 1;
                u.squash_t = 0.85;
                wall_hit = Some((u.x + br * 0.4, u.y - 14.0));
            }
            if u.y < br + 44.0 {
                u.y = br + 44.0;
                u.vy = u.vy.abs() * 0.84;
                u.bounce_count += 1;
                u.squash_t = 0.85;
                wall_hit = Some((u.x, u.y - br * 0.4));
            }

            let mut floor_spark = false;
            if u.y >= fl_y {
                u.y = fl_y;
                u.squash_t = 1.0;
                if u.vy.abs() > 145.0 {
                    u.vy = -u.vy.abs() * 0.68;
                    u.vx *= 0.86;
                    u.bounce_count += 1;
                    floor_spark = true;
                } else {
                    u.vy = 0.0;
                    u.vx = 0.0;
                    u.apex_skill_armed = false;
                    if u.bounce_count >= 2 {
                        u.phase = PetPhase::Cheer;
                        u.phase_t = 0.0;
                        u.ai_timer = 0.95;
                    } else {
                        u.phase = PetPhase::Idle;
                        u.phase_t = 0.0;
                        u.ai_timer = 4.5;
                    }
                    u.bounce_count = 0;
                }
            }
            let (ux, uy) = (u.x, u.y);
            if trail_ready {
                self.spawn_fx(ux, uy - 16.0, 1, FxKind::Orb, elem, false, 0.25);
            }
            if let Some((wx, wy)) = wall_hit {
                self.spawn_fx(wx, wy, 4, FxKind::Spark, elem, false, 0.7);
            }
            if floor_spark {
                self.spawn_fx(ux, fl_y - 4.0, 3, FxKind::Spark, elem, false, 0.55);
            }
            return true;
        }

        if !self.auto_roam || hold_for_hover {
            if self.unit.phase == PetPhase::Stroll {
                let wait = self.idle_rest_secs() * 0.5;
                self.unit.phase = PetPhase::Idle;
                self.unit.phase_t = 0.0;
                self.unit.ai_timer = wait;
                visual_changed = true;
            }
            return visual_changed;
        }

        if ph == PetPhase::Idle {
            self.unit.ai_timer -= wall_dt;
        } else {
            self.unit.ai_timer -= dt;
        }
        let top_y = self.top_roam_y();
        if ph == PetPhase::Idle && self.unit.ai_timer <= 0.0 {
            let roll = self.rand_u32() % 20;
            match self.move_mode {
                MoveMode::Pinball => {
                    if roll < 15 {
                        self.launch_random_pinball(assets);
                    } else if roll < 18 {
                        self.unit.phase = PetPhase::HappyHop;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(1.5, 2.2);
                    } else {
                        let margin_x = 56.0f32.min(self.stage_w * 0.25);
                        let tx = self.randf(margin_x, (self.stage_w - margin_x).max(margin_x + 1.0));
                        let dx = tx - self.unit.x;
                        let spd = self.randf(76.0, 102.0);
                        let dur = (dx.abs() / spd).clamp(0.8, 2.0);
                        self.unit.phase = PetPhase::Stroll;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = dur;
                        self.unit.stroll_vx = if dx >= 0.0 { spd } else { -spd };
                        self.unit.stroll_vy = 0.0;
                        self.unit.facing_left = dx < 0.0;
                    }
                }
                MoveMode::Edge => {
                    // Stay strictly docked along the bottom, left, or right screen edge without blocking center content.
                    self.snap_to_nearest_edge();
                    if roll <= 5 {
                        self.unit.phase = PetPhase::Nap;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(5.5, 9.0);
                        self.speech.t = 0.0;
                        self.speech.text.clear();
                    } else if roll <= 8 {
                        self.unit.phase = PetPhase::HappyHop;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(1.8, 2.4);
                    } else if roll <= 11 {
                        self.unit.phase = PetPhase::LookAround;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(2.0, 2.8);
                        self.spawn_emote(assets, FxKind::Question, 54.0);
                    } else {
                        let on_side = (fl_y - self.unit.y) > 16.0
                            && (self.unit.x <= 60.0 || self.unit.x >= self.stage_w - 60.0);
                        let spd = self.randf(58.0, 82.0);
                        if on_side {
                            let step = self.randf(-220.0, 220.0);
                            let ty = (self.unit.y + step).clamp(top_y, fl_y);
                            let dy = ty - self.unit.y;
                            if dy.abs() < 24.0 {
                                self.unit.ai_timer = self.idle_rest_secs();
                            } else {
                                self.unit.phase = PetPhase::Stroll;
                                self.unit.phase_t = 0.0;
                                self.unit.ai_timer = (dy.abs() / spd).clamp(0.8, 2.6);
                                self.unit.stroll_vx = 0.0;
                                self.unit.stroll_vy = if dy >= 0.0 { spd } else { -spd };
                                self.unit.facing_left = self.unit.x >= self.stage_w * 0.5;
                            }
                        } else {
                            let margin_x = 56.0f32.min(self.stage_w * 0.25);
                            let dir = if self.unit.x < margin_x + 120.0 {
                                1.0
                            } else if self.unit.x > self.stage_w - margin_x - 120.0 {
                                -1.0
                            } else if self.rand_u32() % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            };
                            let dist = self.randf(110.0, 280.0);
                            let tx = (self.unit.x + dir * dist)
                                .clamp(margin_x, (self.stage_w - margin_x).max(margin_x + 1.0));
                            let dx = tx - self.unit.x;
                            self.unit.y = fl_y;
                            self.unit.phase = PetPhase::Stroll;
                            self.unit.phase_t = 0.0;
                            self.unit.ai_timer = (dx.abs() / spd).clamp(0.9, 2.8);
                            self.unit.stroll_vx = if dx >= 0.0 { spd } else { -spd };
                            self.unit.stroll_vy = 0.0;
                            self.unit.facing_left = dx < 0.0;
                        }
                    }
                }
                MoveMode::Free => {
                    if roll <= 4 {
                        self.launch_random_pinball(assets);
                    } else if roll <= 7 {
                        // Cozy VPet nap with gentle breathing and floating pixel Z's.
                        self.unit.phase = PetPhase::Nap;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(5.0, 8.5);
                        self.speech.t = 0.0;
                        self.speech.text.clear();
                    } else if roll <= 9 {
                        // Joyful in-place rhythmic mini-hops + floating musical notes.
                        self.unit.phase = PetPhase::HappyHop;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(1.8, 2.5);
                    } else if roll <= 11 {
                        // Curious left-right glance with a pixel '?' emote.
                        self.unit.phase = PetPhase::LookAround;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = self.randf(2.0, 2.8);
                        self.spawn_emote(assets, FxKind::Question, 54.0);
                    } else {
                        // Calm 2D roaming across the desktop (up/down/left/right/diagonal).
                        let margin_x = 42.0f32.min(self.stage_w * 0.25);
                        let tx = self.randf(margin_x, (self.stage_w - margin_x).max(margin_x + 1.0));
                        let ty = self.randf(top_y, fl_y.max(top_y + 1.0));
                        let dx = tx - self.unit.x;
                        let dy = ty - self.unit.y;
                        let dist = dx.hypot(dy).max(1.0);
                        let spd = self.randf(64.0, 92.0);
                        let dur = (dist / spd).clamp(1.2, 3.0);
                        let vx = (dx / dist) * spd;
                        let vy = (dy / dist) * spd;
                        self.unit.phase = PetPhase::Stroll;
                        self.unit.phase_t = 0.0;
                        self.unit.ai_timer = dur;
                        self.unit.stroll_vx = vx;
                        self.unit.stroll_vy = vy;
                        if vx.abs() > 6.0 {
                            self.unit.facing_left = vx < 0.0;
                        }
                    }
                }
            }
            visual_changed = true;
        } else if ph == PetPhase::Stroll {
            let u = &mut self.unit;
            u.x += u.stroll_vx * dt;
            u.y += u.stroll_vy * dt;
            let min_x = if self.move_mode == MoveMode::Edge { 48.0 } else { 56.0 };
            let max_x = (self.stage_w - min_x).max(min_x);
            if u.x < min_x {
                u.x = min_x;
                u.stroll_vx = u.stroll_vx.abs();
                u.facing_left = false;
            } else if u.x > max_x {
                u.x = max_x;
                u.stroll_vx = -u.stroll_vx.abs();
                u.facing_left = true;
            }
            if u.y < top_y {
                u.y = top_y;
                u.stroll_vy = u.stroll_vy.abs();
            } else if u.y > fl_y {
                u.y = fl_y;
                u.stroll_vy = -u.stroll_vy.abs();
            }
            // Occasional delicate pixel footstep puff while strolling.
            let puff = u.trail_cd <= 0.0;
            if puff {
                u.trail_cd = 0.42;
            }
            let (ux, uy, ci) = (u.x, u.y, u.char_idx);
            if u.ai_timer <= 0.0 {
                let wait = self.idle_rest_secs();
                self.unit.phase = PetPhase::Idle;
                self.unit.phase_t = 0.0;
                self.unit.ai_timer = wait;
            }
            if puff {
                if let Some(m) = assets.chars.get(ci) {
                    self.spawn_fx(ux, uy - 4.0, 1, FxKind::Orb, m.elem, true, 0.22);
                }
            }
            visual_changed = true;
        }
        visual_changed
    }

    pub fn default_state_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA").or_else(|_| std::env::var("LOCALAPPDATA"))
            {
                if !appdata.is_empty() {
                    return PathBuf::from(appdata).join("stella").join("state.json");
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                if !home.is_empty() {
                    return PathBuf::from(home)
                        .join("Library")
                        .join("Application Support")
                        .join("stella")
                        .join("state.json");
                }
            }
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("stella").join("state.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("stella")
                .join("state.json");
        }
        PathBuf::from("stella-state.json")
    }

    pub fn save_state(&self, assets: &AssetStore, path: &Path) -> bool {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let st = SavedState {
            char_dev: assets
                .chars
                .get(self.unit.char_idx)
                .map(|m| m.devname.clone())
                .unwrap_or_default(),
            auto_rotate: self.auto_rotate,
            auto_skill: self.auto_skill,
            move_mode: self.move_mode,
            favs: self
                .favs
                .iter()
                .enumerate()
                .filter_map(|(i, &on)| {
                    if on {
                        assets.chars.get(i).map(|m| m.devname.clone())
                    } else {
                        None
                    }
                })
                .collect(),
        };
        serde_json::to_string_pretty(&st)
            .ok()
            .and_then(|s| fs::write(path, s).ok())
            .is_some()
    }

    pub fn load_state(&mut self, assets: &AssetStore, path: &Path) -> bool {
        let Ok(raw) = fs::read_to_string(path) else {
            return false;
        };
        let Ok(st) = serde_json::from_str::<SavedState>(&raw) else {
            return false;
        };
        if let Some(idx) = assets.find_by_dev(&st.char_dev) {
            self.unit.char_idx = idx;
            self.unit.home_cursor = 0;
            // Refresh startup greeting so it matches the restored character, not default Clarisse.
            self.speak_line(assets, true);
        }
        self.auto_rotate = st.auto_rotate;
        self.auto_skill = st.auto_skill;
        self.move_mode = st.move_mode;
        self.rotate_timer = AUTO_ROTATE_INTERVAL;
        self.favs.fill(false);
        for dev in &st.favs {
            if let Some(idx) = assets.find_by_dev(dev) {
                if let Some(f) = self.favs.get_mut(idx) {
                    *f = true;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::SeqKind;

    #[test]
    fn catalog_and_pet_lifecycle() {
        let mut assets = AssetStore::load(Path::new("assets")).expect("load catalog");
        assert_eq!(assets.chars.len(), 234);
        let clarisse = assets.find_by_dev("clarisse").expect("clarisse");
        assert_eq!(assets.chars[clarisse].elem, Element::Fire);
        assert!(assets.chars[clarisse].has_special);
        assert!(!assets.chars[clarisse].curated_lines.is_empty());
        assert!(assets.chars[clarisse]
            .curated_lines
            .iter()
            .all(|s| s.chars().count() <= 45));

        let mut g = PetEngine::new(&assets, 1280.0, 720.0);
        g.auto_roam = false;
        assert!(assets.ensure_unit(g.unit.char_idx));
        assert_eq!(
            assets.active_sprite.seqs[UnitSeq::SpecialLand as usize].kind,
            SeqKind::Pass
        );
        assert_eq!(
            assets.active_sprite.seqs[UnitSeq::SpecialPose as usize].kind,
            SeqKind::Once
        );
        assert!(assets.active_sprite.seqs[UnitSeq::SpecialPose as usize]
            .frames
            .iter()
            .all(|f| f.hold_ticks <= 6));

        // Special performance: clears dialogue cleanly.
        assert!(g.play_special(&assets));
        assert_eq!(g.unit.phase, PetPhase::SpecialLand);
        assert!(g.speech.text.is_empty() && g.speech.t == 0.0);
        let mut saw_pose = false;
        for _ in 0..400 {
            if g.unit.phase == PetPhase::Idle {
                break;
            }
            g.step(&assets, 0.02, false);
            if g.unit.phase == PetPhase::SpecialPose {
                saw_pose = true;
            }
        }
        assert!(saw_pose);
        assert_eq!(g.unit.phase, PetPhase::Idle);

        // Direct left-drag placement: in Free mode pet stays right where dropped; in Edge mode snaps to nearest edge
        g.auto_roam = false;
        g.set_move_mode(MoveMode::Free);
        let (orig_x, orig_y) = (g.unit.x, g.unit.y);
        g.begin_drag_move(orig_x, orig_y);
        assert_eq!(g.unit.phase, PetPhase::DragMove);
        g.update_drag_move(420.0, 210.0);
        g.end_drag_move();
        assert_eq!(g.unit.phase, PetPhase::Idle);
        for _ in 0..20 {
            g.step(&assets, 0.02, false);
        }
        assert!((g.unit.x - 420.0).abs() < 1.0 && (g.unit.y - 210.0).abs() < 1.0);

        // Edge mode: snaps to bottom/side edge and patrols strictly along that edge without leaving it
        g.set_move_mode(MoveMode::Edge);
        assert!((g.unit.y - g.floor_y()).abs() < 1.0);
        g.auto_roam = true;
        for _ in 0..300 {
            if g.unit.phase == PetPhase::Idle {
                g.unit.ai_timer = 0.0;
            }
            g.step(&assets, 0.04, false);
            assert_ne!(g.unit.phase, PetPhase::PinballBounce);
            assert!((g.unit.y - g.floor_y()).abs() < 1.0);
        }

        // Pinball mode: autonomously launches pinball arcs
        g.set_move_mode(MoveMode::Pinball);
        let mut saw_auto_pinball = false;
        for _ in 0..200 {
            if g.unit.phase == PetPhase::Idle {
                g.unit.ai_timer = 0.0;
            }
            g.step(&assets, 0.04, false);
            if g.unit.phase == PetPhase::PinballBounce {
                saw_auto_pinball = true;
                break;
            }
        }
        assert!(saw_auto_pinball);
        g.set_move_mode(MoveMode::Free);
        g.auto_roam = false;

        // Pinball edge bounce & apex auto-skill trigger
        g.unit.x = 40.0;
        g.unit.y = 400.0;
        g.auto_skill = false;
        g.launch_unit(&assets, -500.0, -300.0);
        for _ in 0..10 {
            g.step(&assets, 0.02, false);
        }
        assert!(g.unit.vx > 0.0);
        assert_ne!(g.unit.phase, PetPhase::SkillReady);

        // Apex auto-skill ON: triggers crisp skill_ready right at the top of a pinball arc
        g.auto_skill = true;
        g.unit.x = 640.0;
        g.unit.y = g.floor_y();
        g.launch_unit(&assets, 180.0, -480.0);
        let mut saw_apex_skill = false;
        for _ in 0..120 {
            g.step(&assets, 0.02, false);
            if g.unit.phase == PetPhase::SkillReady {
                saw_apex_skill = true;
                break;
            }
        }
        assert!(saw_apex_skill);
        assert!(!g.skill_rings.is_empty());
        assert_eq!(g.skill_rings[0].elem, Element::Fire);
        assert_eq!(g.skill_rings[0].shape, SkillShape::Front);
        assert!(g.particles.iter().any(|p| p.kind == FxKind::FireEmber && p.grav < 0.0));

        // Verify distinct (Element x SkillShape) choreography: Water+Burst echo ripple & Wind+Heal rising '+'
        let sonia = assets.find_by_dev("brown_fighter").expect("brown_fighter");
        g.set_char(&assets, sonia);
        g.particles.clear();
        g.skill_rings.clear();
        assert!(g.play_active_skill(&assets, None));
        assert_eq!(g.skill_rings.len(), 1);
        assert_eq!(g.skill_rings[0].elem, Element::Water);
        assert_eq!(g.skill_rings[0].shape, SkillShape::Burst);
        assert!(g.particles.iter().any(|p| p.kind == FxKind::WaterDrop && p.grav > 0.0));
        for _ in 0..10 {
            g.step(&assets, 0.02, false);
        }
        assert!(g.skill_rings.iter().any(|r| r.elem == Element::Water && r.layer == 1));

        let phiria = assets.find_by_dev("wind_oracle").expect("wind_oracle");
        g.set_char(&assets, phiria);
        g.particles.clear();
        g.skill_rings.clear();
        assert!(g.play_active_skill(&assets, None));
        assert_eq!(g.skill_rings[0].shape, SkillShape::Heal);
        assert!(g.particles.iter().any(|p| p.kind == FxKind::HealPlus && p.grav < 0.0));

        let marina = assets.find_by_dev("pirates_girl").expect("pirates_girl");
        assert_eq!(assets.chars[marina].elem, Element::Fire);
        assert_eq!(assets.chars[marina].skill_shape, SkillShape::Orbit);
        assert_ne!(assets.chars[marina].skill_shape, assets.chars[clarisse].skill_shape);
        g.set_char(&assets, clarisse);

        // Ceiling-bounce apex: hard upward launch touching top edge still triggers apex skill
        g.unit.x = 640.0;
        g.unit.y = 140.0;
        g.launch_unit(&assets, 120.0, -760.0);
        let mut saw_ceil_apex = false;
        for _ in 0..40 {
            g.step(&assets, 0.02, false);
            if g.unit.phase == PetPhase::SkillReady {
                saw_ceil_apex = true;
                break;
            }
        }
        assert!(saw_ceil_apex);

        // 2D Roaming: verify autonomous idle eventually walks in both X and Y
        g.auto_roam = true;
        g.unit.x = 640.0;
        g.unit.y = g.floor_y();
        g.unit.phase = PetPhase::Idle;
        g.unit.ai_timer = 0.0;
        let (sx, sy) = (g.unit.x, g.unit.y);
        let mut moved_y = false;
        for _ in 0..800 {
            if g.unit.phase == PetPhase::Idle {
                g.unit.ai_timer = 0.0;
            }
            g.step(&assets, 0.04, false);
            if (g.unit.y - sy).abs() > 10.0 {
                moved_y = true;
                break;
            }
        }
        assert!(moved_y && (g.unit.x - sx).abs() > 1.0);

        // VPet micro-behaviors: Nap ticks at low-power 15 FPS, emits SleepZ, and wakes with '!' on poke
        g.particles.clear();
        g.skill_rings.clear();
        g.speech.t = 0.0;
        g.unit.squash_t = 0.0;
        g.unit.phase = PetPhase::Nap;
        g.unit.phase_t = 0.0;
        g.unit.ai_timer = 6.0;
        assert_eq!(g.next_tick_delay(false), Duration::from_millis(66));
        g.step(&assets, 0.06, false);
        assert!(g.particles.iter().any(|p| p.kind == FxKind::SleepZ));
        g.poke_unit(&assets);
        assert_eq!(g.unit.phase, PetPhase::Cheer);
        assert!(g.particles.iter().any(|p| p.kind == FxKind::Exclaim));

        // Adaptive tick cadence: 30 FPS while strolling, multi-second exact sleep when calm idle
        g.particles.clear();
        g.skill_rings.clear();
        g.speech.t = 0.0;
        g.unit.squash_t = 0.0;
        g.unit.phase = PetPhase::Stroll;
        assert_eq!(g.next_tick_delay(false), Duration::from_millis(33));
        g.unit.phase = PetPhase::Idle;
        g.unit.ai_timer = 8.0;
        g.idle_chatter_t = 30.0;
        assert!(g.next_tick_delay(false) >= Duration::from_secs(3));

        // Auto-rotate: switches cleanly when idle & persists in state JSON
        let fox = assets.find_by_dev("fox_oracle").expect("fox_oracle");
        g.set_char(&assets, fox);
        g.toggle_auto_rotate();
        g.toggle_auto_skill();
        assert!(g.auto_rotate);
        assert!(!g.auto_skill);
        g.unit.phase = PetPhase::Idle;
        g.rotate_timer = 0.05;
        assert!(g.step(&assets, 0.1, false));
        assert_ne!(g.unit.char_idx, fox);

        // State JSON roundtrip
        g.set_char(&assets, fox);
        g.set_move_mode(MoveMode::Pinball);
        g.toggle_favorite(fox);
        let tmp = std::env::temp_dir().join("stella_solo_state.json");
        assert!(g.save_state(&assets, &tmp));
        let mut g2 = PetEngine::new(&assets, 1280.0, 720.0);
        assert!(g2.load_state(&assets, &tmp));
        assert_eq!(g2.unit.char_idx, fox);
        assert_eq!(g2.speech.text, assets.chars[fox].curated_lines[0]);
        assert!(g2.auto_rotate);
        assert!(!g2.auto_skill);
        assert_eq!(g2.move_mode, MoveMode::Pinball);
        assert!(g2.favs[fox]);
        let _ = fs::remove_file(&tmp);
    }
}
