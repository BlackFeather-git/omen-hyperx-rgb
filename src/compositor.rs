use std::time::{Duration, Instant};
use crate::anim::get_anim_frame_colors;
use crate::color::Color;
use crate::state::AppState;

pub const CROSSFADE_DURATION: Duration = Duration::from_millis(700);
pub const PHOSPHOR_HALF_LIFE: Duration = Duration::from_millis(120);

#[derive(Debug, Clone)]
pub struct PhosphorDecay {
    pub buffer: [Color; 4],
    pub last_tick: Instant,
    pub half_life: Duration,
    pub enabled: bool,
}

impl PhosphorDecay {
    pub fn new(initial: &[Color; 4]) -> Self {
        Self {
            buffer: *initial,
            last_tick: Instant::now(),
            half_life: PHOSPHOR_HALF_LIFE,
            enabled: true,
        }
    }

    #[inline]
    pub fn reset(&mut self, colors: &[Color; 4]) {
        self.buffer = *colors;
        self.last_tick = Instant::now();
    }

    #[inline]
    pub fn apply(&mut self, target: &[Color; 4], now: Instant) -> [Color; 4] {
        if !self.enabled || self.half_life.is_zero() {
            self.buffer = *target;
            self.last_tick = now;
            return *target;
        }

        let elapsed = now.saturating_duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;

        // Reset if system suspended or huge pause (> 1 second)
        if elapsed > 1.0 {
            self.buffer = *target;
            return *target;
        }

        // Half-life exponential decay factor: 2^(-elapsed / half_life)
        let decay_factor = (-elapsed * (std::f64::consts::LN_2 / self.half_life.as_secs_f64())).exp();

        let mut out = [Color::BLACK; 4];
        for i in 0..4 {
            let decayed = self.buffer[i].scale(decay_factor);
            let blended = Color::max_channelwise(target[i], decayed);
            self.buffer[i] = blended;
            out[i] = blended;
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct CrossFade {
    from_colors: [Color; 4],
    start_time: Instant,
    duration: Duration,
    active: bool,
}

impl Default for CrossFade {
    fn default() -> Self {
        Self::new()
    }
}

impl CrossFade {
    pub fn new() -> Self {
        Self {
            from_colors: [Color::BLACK; 4],
            start_time: Instant::now(),
            duration: CROSSFADE_DURATION,
            active: false,
        }
    }

    #[inline]
    #[allow(dead_code)]
    pub fn with_duration(duration: Duration) -> Self {
        Self {
            duration,
            ..Self::new()
        }
    }

    #[inline]
    pub fn start(&mut self, committed_colors: &[Color; 4]) {
        self.from_colors = *committed_colors;
        self.start_time = Instant::now();
        self.active = true;
    }

    #[allow(dead_code)]
    #[inline]
    pub fn is_active(&self) -> bool {
        self.active && self.sample(Instant::now()).is_some()
    }

    /// Pure query for current transition progress (Hermite cubic smoothstep),
    /// or None if complete/inactive.
    #[inline]
    pub fn sample(&self, now: Instant) -> Option<f64> {
        if !self.active {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.start_time);
        if elapsed >= self.duration || self.duration.is_zero() {
            None
        } else {
            let t = (elapsed.as_secs_f64() / self.duration.as_secs_f64()).clamp(0.0, 1.0);
            Some(t * t * (3.0 - 2.0 * t))
        }
    }

    /// Stateful sample that automatically clears `self.active = false` once the fade finishes.
    #[inline]
    pub fn advance(&mut self, now: Instant) -> Option<f64> {
        let progress = self.sample(now);
        if progress.is_none() {
            self.active = false;
        }
        progress
    }

    /// Linear sRGB crossfade (preserves exact behavior for unit tests & direct RGB fades).
    #[inline]
    #[allow(dead_code)]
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

    /// Perceptual OKLCH crossfade (prevents muddy dips when switching between contrasting presets).
    #[inline]
    pub fn apply_oklch(&self, target_colors: &[Color; 4], t: f64) -> [Color; 4] {
        if !self.active || t >= 1.0 {
            *target_colors
        } else {
            [
                Color::lerp_oklch(self.from_colors[0], target_colors[0], t),
                Color::lerp_oklch(self.from_colors[1], target_colors[1], t),
                Color::lerp_oklch(self.from_colors[2], target_colors[2], t),
                Color::lerp_oklch(self.from_colors[3], target_colors[3], t),
            ]
        }
    }
}

pub struct Compositor {
    pub cross_fade: CrossFade,
    pub phosphor: PhosphorDecay,
    pub last_rendered: [Color; 4],
}

impl Compositor {
    pub fn new(initial_colors: &[Color; 4]) -> Self {
        Self {
            cross_fade: CrossFade::new(),
            phosphor: PhosphorDecay::new(initial_colors),
            last_rendered: *initial_colors,
        }
    }

    #[inline]
    pub fn trigger_cross_fade(&mut self, committed_frame: &[Color; 4]) {
        // Avoid triggering a redundant crossfade if the frame hasn't changed
        if &self.last_rendered != committed_frame || !self.cross_fade.active {
            self.cross_fade.start(committed_frame);
            self.phosphor.reset(committed_frame);
        }
    }

    /// Layer 0: Evaluate base theme with zero intermediate hex-string allocations on animated presets.
    #[inline]
    pub fn eval_layer_0(&self, state: &AppState, anim_t: f64) -> [Color; 4] {
        if state.mode == "animated" {
            get_anim_frame_colors(&state.preset, anim_t)
        } else {
            [
                Color::from_hex(&state.colors[0]).unwrap_or(Color::BLACK),
                Color::from_hex(&state.colors[1]).unwrap_or(Color::BLACK),
                Color::from_hex(&state.colors[2]).unwrap_or(Color::BLACK),
                Color::from_hex(&state.colors[3]).unwrap_or(Color::BLACK),
            ]
        }
    }

    /// Composite: Layer 0 -> Layer 1 (Modifiers) -> Layer 2 (Overlays) -> Phosphor -> Cross-Fade
    pub fn render(
        &mut self,
        base_colors: [Color; 4],
        modifier_layer_1: Option<[Color; 4]>,
        overlay_layer_2: Option<[Color; 4]>,
    ) -> [Color; 4] {
        // Step 1: Base layer or Layer 1 modifier (CAVA, GameMode, LockScreen)
        let mid = modifier_layer_1.unwrap_or(base_colors);

        // Step 2: Emergency Overlays (e.g. low battery / lightning flash)
        let combined = overlay_layer_2.unwrap_or(mid);

        // Step 3: Phosphor Persistence Decay (analog phosphor glow & sustained motion trail)
        let phosphor_frame = self.phosphor.apply(&combined, Instant::now());

        // Step 4: Cross-Fade interpolation as the FINAL step (automatically deactivating when done)
        let final_frame = if let Some(t) = self.cross_fade.advance(Instant::now()) {
            self.cross_fade.apply_oklch(&phosphor_frame, t)
        } else {
            phosphor_frame
        };

        self.last_rendered = final_frame;
        final_frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cross_fade_sample_inactive() {
        let cf = CrossFade::new();
        assert_eq!(cf.sample(Instant::now()), None);
        assert!(!cf.is_active());
    }

    #[test]
    fn test_cross_fade_sample_endpoints() {
        let mut cf = CrossFade::new();
        let initial = [Color::new(0, 0, 0); 4];
        cf.start(&initial);

        let t0 = cf.sample(cf.start_time).unwrap();
        assert!(t0 < 0.001);

        let mid_instant = cf.start_time + cf.duration / 2;
        let t_mid = cf.sample(mid_instant).unwrap();
        assert!((t_mid - 0.5).abs() < 0.01);

        let end_instant = cf.start_time + cf.duration;
        assert_eq!(cf.advance(end_instant), None);
        assert!(!cf.active, "CrossFade::advance must deactivate once duration elapses");
    }

    #[test]
    fn test_cross_fade_apply_lerp() {
        let mut cf = CrossFade::new();
        let from = [Color::new(0, 0, 0); 4];
        let target = [Color::new(100, 100, 100); 4];
        cf.start(&from);

        let blended = cf.apply(&target, 0.5);
        assert_eq!(blended[0], Color::new(50, 50, 50));
    }

    #[test]
    fn test_phosphor_decay_toward_black() {
        let initial = [Color::new(200, 200, 200); 4];
        let mut phosphor = PhosphorDecay::new(&initial);
        let target = [Color::BLACK; 4];

        // Advance by exactly 1 half-life (120ms)
        let t_half = phosphor.last_tick + Duration::from_millis(120);
        let out = phosphor.apply(&target, t_half);

        // At 1 half-life, 200 should decay to ~100 (approx +/- 2)
        assert!((out[0].r as i32 - 100).abs() <= 2);
    }

    #[test]
    fn test_phosphor_instant_peak_rise() {
        let initial = [Color::BLACK; 4];
        let mut phosphor = PhosphorDecay::new(&initial);
        let peak = [Color::new(255, 128, 64); 4];

        let out = phosphor.apply(&peak, Instant::now());
        assert_eq!(out, peak, "Rising to peak must have zero lag");
    }

    #[test]
    fn test_phosphor_static_preservation() {
        let red = [Color::new(255, 0, 0); 4];
        let mut phosphor = PhosphorDecay::new(&red);

        // Advancing with same target maintains identical value
        let t1 = phosphor.last_tick + Duration::from_millis(50);
        let out = phosphor.apply(&red, t1);
        assert_eq!(out, red, "Static target color must not change under phosphor decay");
    }
}