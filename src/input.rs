use crate::assets::AssetStore;
use crate::pet::{PetEngine, PetPhase};
use crate::render::{DockBtn, Renderer, UiState};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerBtn {
    Left,
    Right,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct InputOutcome {
    pub handled: bool,
    pub exit: bool,
}

pub struct InputController {
    press_pos: (f32, f32),
    pressing_left_unit: bool,
    dragging_move: bool,
    pressing_right_unit: bool,
    pressing_launch_btn: bool,
    dragging_aim: bool,
    last_click_time: Instant,
    pending_poke_at: Option<Instant>,
}

impl InputController {
    pub fn new() -> Self {
        Self {
            press_pos: (0.0, 0.0),
            pressing_left_unit: false,
            dragging_move: false,
            pressing_right_unit: false,
            pressing_launch_btn: false,
            dragging_aim: false,
            last_click_time: Instant::now() - Duration::from_secs(5),
            pending_poke_at: None,
        }
    }

    pub fn is_pointer_grabbed(&self) -> bool {
        self.pressing_left_unit || self.pressing_right_unit || self.pressing_launch_btn
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging_move || self.dragging_aim
    }

    pub fn has_pending_click(&self) -> bool {
        self.pending_poke_at.is_some()
    }

    pub fn poll_pending(&mut self, assets: &AssetStore, engine: &mut PetEngine) -> bool {
        if let Some(at) = self.pending_poke_at {
            if Instant::now() >= at {
                self.pending_poke_at = None;
                engine.poke_unit(assets);
                return true;
            }
        }
        false
    }

    pub fn picker_max_page(assets: &AssetStore, engine: &PetEngine, ui: &UiState) -> usize {
        let n = assets
            .filter(ui.picker_filter, &engine.favs, &ui.picker_search)
            .len();
        let page_size = Renderer::picker_page_size(engine).max(1);
        ((n + page_size - 1) / page_size).saturating_sub(1)
    }

    pub fn on_leave(&mut self, ui: &mut UiState) {
        ui.hovered = false;
        ui.hovered_dock = None;
        ui.picker_hover_cell = None;
    }

    pub fn on_scroll(
        &mut self,
        up: bool,
        assets: &AssetStore,
        engine: &PetEngine,
        ui: &mut UiState,
    ) -> bool {
        if !ui.picker_open {
            return false;
        }
        if up && ui.picker_page > 0 {
            ui.picker_page -= 1;
            return true;
        }
        if !up && ui.picker_page < Self::picker_max_page(assets, engine, ui) {
            ui.picker_page += 1;
            return true;
        }
        false
    }

    pub fn on_motion(&mut self, px: f32, py: f32, engine: &mut PetEngine, ui: &mut UiState) {
        let hit_u = engine.hit_unit(px, py);
        if hit_u && !ui.picker_open && !self.is_dragging() {
            engine.glance_at(px);
        }
        ui.hovered_dock = Renderer::hit_dock(engine, ui, px, py);
        ui.picker_hover_cell = None;
        if ui.picker_open && Renderer::picker_rect(engine).contains(px, py) {
            let page_size = Renderer::picker_page_size(engine);
            for s in 0..page_size {
                if Renderer::picker_cell_rect(engine, s).contains(px, py) {
                    ui.picker_hover_cell = Some(s);
                    break;
                }
            }
        }
        let dock_zone = Renderer::dock_bar_rect(engine).expanded(18.0);
        ui.hovered = hit_u
            || ui.hovered_dock.is_some()
            || ui.picker_open
            || dock_zone.contains(px, py);

        if self.pressing_left_unit {
            if !self.dragging_move && (px - self.press_pos.0).hypot(py - self.press_pos.1) > 6.0 {
                self.dragging_move = true;
                self.pending_poke_at = None;
                ui.picker_open = false;
                engine.begin_drag_move(self.press_pos.0, self.press_pos.1);
            }
            if self.dragging_move {
                engine.update_drag_move(px, py);
            }
        }

        if self.pressing_right_unit {
            engine.update_drag_aim(px, py);
        } else if self.pressing_launch_btn {
            if !self.dragging_aim && (px - self.press_pos.0).hypot(py - self.press_pos.1) > 8.0 {
                self.dragging_aim = true;
                ui.picker_open = false;
                engine.begin_drag_aim(px, py);
            }
            if self.dragging_aim {
                engine.update_drag_aim(px, py);
            }
        }
    }

    pub fn on_press(
        &mut self,
        btn: PointerBtn,
        px: f32,
        py: f32,
        assets: &mut AssetStore,
        engine: &mut PetEngine,
        ui: &mut UiState,
        state_path: &Path,
    ) -> InputOutcome {
        let mut out = InputOutcome::default();

        if ui.picker_open {
            if Renderer::picker_rect(engine).contains(px, py) {
                out.handled = true;
                if btn == PointerBtn::Left {
                    if Renderer::picker_close_rect(engine).contains(px, py) {
                        ui.picker_open = false;
                        ui.picker_search.clear();
                        return out;
                    }
                    if Renderer::picker_gacha_rect(engine).contains(px, py) {
                        engine.roll_random_char(assets, ui.picker_filter);
                        assets.ensure_unit(engine.unit.char_idx);
                        engine.save_state(assets, state_path);
                        return out;
                    }
                    for i in 0..8 {
                        if Renderer::picker_filter_rect(engine, i).contains(px, py) {
                            ui.picker_filter = if i == 0 {
                                -1
                            } else if i == 1 {
                                -2
                            } else {
                                i as i32 - 2
                            };
                            engine.rotate_filter = ui.picker_filter;
                            ui.picker_page = 0;
                            return out;
                        }
                    }
                    if Renderer::picker_prev_rect(engine).contains(px, py) && ui.picker_page > 0 {
                        ui.picker_page -= 1;
                        return out;
                    }
                    if Renderer::picker_next_rect(engine).contains(px, py)
                        && ui.picker_page < Self::picker_max_page(assets, engine, ui)
                    {
                        ui.picker_page += 1;
                        return out;
                    }
                }
                let list = assets.filter(ui.picker_filter, &engine.favs, &ui.picker_search);
                let page_size = Renderer::picker_page_size(engine);
                for s in 0..page_size {
                    if !Renderer::picker_cell_rect(engine, s).contains(px, py) {
                        continue;
                    }
                    let idx = ui.picker_page * page_size + s;
                    if let Some(&ci) = list.get(idx) {
                        if btn == PointerBtn::Right {
                            engine.toggle_favorite(ci);
                            engine.save_state(assets, state_path);
                        } else {
                            engine.set_char(assets, ci);
                            assets.ensure_unit(engine.unit.char_idx);
                            engine.save_state(assets, state_path);
                            ui.picker_open = false;
                        }
                    }
                    return out;
                }
                return out;
            } else if !Renderer::dock_bar_rect(engine).contains(px, py) {
                ui.picker_open = false;
            }
        }

        if btn == PointerBtn::Right {
            if let Some(hbtn) = Renderer::hit_dock(engine, ui, px, py) {
                match hbtn {
                    DockBtn::Skill => {
                        engine.toggle_auto_skill();
                        engine.save_state(assets, state_path);
                        out.handled = true;
                        return out;
                    }
                    DockBtn::MoveMode => {
                        engine.cycle_move_mode(false);
                        engine.save_state(assets, state_path);
                        out.handled = true;
                        return out;
                    }
                    _ => {}
                }
            }
            if engine.hit_unit(px, py) {
                ui.picker_open = false;
                self.pending_poke_at = None;
                self.pressing_right_unit = true;
                self.press_pos = (px, py);
                self.dragging_aim = true;
                engine.begin_drag_aim(px, py);
                out.handled = true;
            }
            return out;
        }

        if let Some(dock_btn) = Renderer::hit_dock(engine, ui, px, py) {
            out.handled = true;
            match dock_btn {
                DockBtn::Prev => {
                    engine.step_char(assets, -1, ui.picker_filter);
                    assets.ensure_unit(engine.unit.char_idx);
                    engine.save_state(assets, state_path);
                }
                DockBtn::Char => {
                    ui.picker_open = !ui.picker_open;
                }
                DockBtn::Next => {
                    engine.step_char(assets, 1, ui.picker_filter);
                    assets.ensure_unit(engine.unit.char_idx);
                    engine.save_state(assets, state_path);
                }
                DockBtn::Skill => {
                    ui.picker_open = false;
                    engine.play_active_skill(assets, None);
                }
                DockBtn::Launch => {
                    ui.picker_open = false;
                    self.pressing_launch_btn = true;
                    self.press_pos = (px, py);
                    self.dragging_aim = false;
                }
                DockBtn::MoveMode => {
                    engine.cycle_move_mode(true);
                    engine.save_state(assets, state_path);
                }
                DockBtn::AutoRotate => {
                    engine.toggle_auto_rotate();
                    engine.save_state(assets, state_path);
                }
                DockBtn::Quit => {
                    engine.save_state(assets, state_path);
                    out.exit = true;
                }
            }
            return out;
        }

        if engine.hit_unit(px, py) {
            self.pressing_left_unit = true;
            self.press_pos = (px, py);
            self.dragging_move = false;
            out.handled = true;
        }
        out
    }

    pub fn on_release(
        &mut self,
        btn: PointerBtn,
        assets: &AssetStore,
        engine: &mut PetEngine,
    ) -> bool {
        if btn == PointerBtn::Right && self.pressing_right_unit {
            self.pressing_right_unit = false;
            self.dragging_aim = false;
            engine.release_drag_aim(assets);
            return true;
        }
        if btn == PointerBtn::Left && self.pressing_launch_btn {
            self.pressing_launch_btn = false;
            if self.dragging_aim {
                self.dragging_aim = false;
                engine.release_drag_aim(assets);
            } else {
                engine.launch_random_pinball(assets);
            }
            return true;
        }
        if btn != PointerBtn::Left || !self.pressing_left_unit {
            return false;
        }
        self.pressing_left_unit = false;
        if self.dragging_move {
            self.dragging_move = false;
            engine.end_drag_move();
        } else {
            let now = Instant::now();
            let is_dbl = now.duration_since(self.last_click_time) < Duration::from_millis(300);
            if is_dbl {
                // Cancel first-click pending dialogue so double-clicking plays pure special cut-in.
                self.pending_poke_at = None;
                self.last_click_time = now - Duration::from_secs(5);
                engine.play_special(assets);
            } else {
                self.last_click_time = now;
                if engine.unit.phase == PetPhase::PinballBounce {
                    engine.poke_unit(assets);
                } else {
                    self.pending_poke_at = Some(now + Duration::from_millis(220));
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_cancels_pending_dialogue_and_right_drag_aims() {
        let mut assets = AssetStore::load(Path::new("assets")).expect("load assets");
        let mut engine = PetEngine::new(&assets, 1280.0, 720.0);
        engine.auto_roam = false;
        engine.speech.t = 0.0;
        engine.speech.text.clear();
        let mut ui = UiState::new();
        let mut ctrl = InputController::new();
        let state = std::env::temp_dir().join("stella_input_test.json");
        let (ux, uy) = (engine.unit.x, engine.unit.y - 18.0);

        // Double-click: first click queues pending poke; second click cancels it & plays special.
        ctrl.on_press(PointerBtn::Left, ux, uy, &mut assets, &mut engine, &mut ui, &state);
        ctrl.on_release(PointerBtn::Left, &assets, &mut engine);
        assert!(ctrl.has_pending_click());
        assert!(engine.speech.text.is_empty());

        ctrl.on_press(PointerBtn::Left, ux, uy, &mut assets, &mut engine, &mut ui, &state);
        ctrl.on_release(PointerBtn::Left, &assets, &mut engine);
        assert!(!ctrl.has_pending_click());
        assert_eq!(engine.unit.phase, PetPhase::SpecialLand);
        assert!(engine.speech.text.is_empty());

        // Right-press + drag immediately aims slingshot and never opens picker.
        engine.unit.phase = PetPhase::Idle;
        ctrl.on_press(PointerBtn::Right, ux, uy, &mut assets, &mut engine, &mut ui, &state);
        assert!(engine.drag_active && !ui.picker_open);
        ctrl.on_motion(ux - 40.0, uy + 30.0, &mut engine, &mut ui);
        ctrl.on_release(PointerBtn::Right, &assets, &mut engine);
        assert_eq!(engine.unit.phase, PetPhase::PinballBounce);
        assert!(!ui.picker_open);
    }
}
