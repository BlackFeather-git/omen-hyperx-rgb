use std::time::{Duration, Instant};
use crate::anim::get_anim_frame;
use crate::color::Color;
use crate::state::AppState;

pub const CROSSFADE_DURATION: Duration = Duration::from_millis(500);

pub struct CrossFade {
    from_colors: [Color; 4],
    start_time: Instant,
    duration: Duration,
    active: bool,
}

impl CrossFade {
    pub fn new() -> Self {
        Self {
            from_colors: [Color::new(0, 0, 0); 4],
            start_time: Instant::now(),
            duration: CROSSFADE_DURATION,
            active: false,
        }
    }

    pub fn start(&mut self, committed_colors: &[Color; 4]) {
        self.from_colors = *committed_colors;
        self.start_time = Instant::now();
        self.active = true;
    }

    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Pure query for current transition progress (Hermite curve), or None if complete/inactive.
    pub fn sample(&self, now: Instant) -> Option<f64> {
        if !self.active {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.start_time);
        if elapsed >= self.duration {
            None
        } else {
            let t = elapsed.as_secs_f64() / self.duration.as_secs_f64();
            Some(t * t * (3.0 - 2.0 * t))
        }
    }

    pub fn apply(&self, target_colors: &[Color; 4], t: f64) -> [Color; 4] {
        if !self.active || t >= 1.0 {
            *target_colors
        } else {
            [
                Color::lerp(self.from_colors[0], target_colors[0], t),
                Color::lerp(self.from_colors[1], target_colors[1], t),
                Color::lerp(self.from_colors[2], target_colors[2], t),
                Color::lerp(self.from_colors[3], target_colors[3], t),
            ]
        }
    }
}

pub struct Compositor {
    pub cross_fade: CrossFade,
    pub last_rendered: [Color; 4],
}

impl Compositor {
    pub fn new(initial_colors: &[Color; 4]) -> Self {
        Self {
            cross_fade: CrossFade::new(),
            last_rendered: *initial_colors,
        }
    }

    pub fn trigger_cross_fade(&mut self, committed_frame: &[Color; 4]) {
        self.cross_fade.start(committed_frame);
    }

    // Layer 0: Evaluate base theme
    pub fn eval_layer_0(&self, state: &AppState, anim_t: f64) -> [Color; 4] {
        if state.mode == "animated" {
            let hexes = get_anim_frame(&state.preset, anim_t);
            [
                Color::from_hex(&hexes[0]).unwrap_or(Color::new(0, 0, 0)),
                Color::from_hex(&hexes[1]).unwrap_or(Color::new(0, 0, 0)),
                Color::from_hex(&hexes[2]).unwrap_or(Color::new(0, 0, 0)),
                Color::from_hex(&hexes[3]).unwrap_or(Color::new(0, 0, 0)),
            ]
        } else {
            [
                Color::from_hex(&state.colors[0]).unwrap_or(Color::new(0, 0, 0)),
                Color::from_hex(&state.colors[1]).unwrap_or(Color::new(0, 0, 0)),
                Color::from_hex(&state.colors[2]).unwrap_or(Color::new(0, 0, 0)),
                Color::from_hex(&state.colors[3]).unwrap_or(Color::new(0, 0, 0)),
            ]
        }
    }

    // Composite: Layer 0 -> Layer 1 (Modifiers) -> Layer 2 (Cross-Fade & Overlays)
    pub fn render(
        &mut self,
        base_colors: [Color; 4],
        modifier_layer_1: Option<[Color; 4]>,
        overlay_layer_2: Option<[Color; 4]>,
    ) -> [Color; 4] {
        // Step 1: Base layer or Layer 1 modifier
        let mid = modifier_layer_1.unwrap_or(base_colors);

        // Step 2: Layer 2 Cross-Fade interpolation
        let blended = if let Some(t) = self.cross_fade.sample(Instant::now()) {
            self.cross_fade.apply(&mid, t)
        } else {
            mid
        };

        // Step 3: Layer 2 Emergency Overlays (e.g. low battery override)
        let final_frame = overlay_layer_2.unwrap_or(blended);

        self.last_rendered = final_frame;
        final_frame
    }
}
