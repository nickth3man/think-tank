//! Motion primitives.
//!
//! Two kinds of movement, on purpose:
//!
//! * State that should feel physical (selection, reveal, score sweep) uses a
//!   damped spring integrated with the real frame delta, so it is frame-rate
//!   independent and settles rather than stopping on a fixed timer.
//! * Pointers and presses use short exponential approaches, which read as
//!   instant but never snap.
//!
//! Reduced motion is honoured through `THINK_TANK_REDUCE_MOTION` and the in-app
//! toggle. The windowing stack does not surface the macOS accessibility flag, so
//! that system setting cannot be read here; this is documented rather than
//! guessed.

use egui::{Context, Id};

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    value: f32,
    target: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
            stiffness: 320.0,
            damping: 30.0,
        }
    }

    pub fn soft(value: f32) -> Self {
        Self {
            stiffness: 180.0,
            damping: 26.0,
            ..Self::new(value)
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    pub fn jump(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn settled(&self) -> bool {
        (self.target - self.value).abs() < 0.0015 && self.velocity.abs() < 0.02
    }

    /// Advance by `dt` seconds. Returns true while the spring is still moving.
    pub fn step(&mut self, dt: f32, reduced: bool) -> bool {
        if reduced {
            self.jump(self.target);
            return false;
        }
        let dt = dt.clamp(1.0 / 240.0, 1.0 / 20.0);
        // Semi-implicit Euler: stable for the stiffnesses used here.
        let accel = -self.stiffness * (self.value - self.target) - self.damping * self.velocity;
        self.velocity += accel * dt;
        self.value += self.velocity * dt;
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// A value that chases a target with a short time constant.
#[derive(Debug, Clone, Copy, Default)]
pub struct Approach {
    value: f32,
    target: f32,
}

impl Approach {
    pub fn new(value: f32) -> Self {
        Self {
            value,
            target: value,
        }
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    pub fn jump(&mut self, value: f32) {
        self.value = value;
        self.target = value;
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn step(&mut self, dt: f32, tau: f32, reduced: bool) -> bool {
        if reduced {
            self.value = self.target;
            return false;
        }
        let k = 1.0 - (-dt.max(0.0) / tau.max(1e-4)).exp();
        self.value += (self.target - self.value) * k;
        (self.target - self.value).abs() > 0.001
    }
}

/// Frame delta, clamped so a stall cannot teleport an animation.
pub fn dt(ctx: &Context) -> f32 {
    ctx.input(|i| i.stable_dt).clamp(1.0 / 240.0, 1.0 / 20.0)
}

pub fn time(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

/// A looping 0..1 phase, used for flow pulses.
pub fn phase(ctx: &Context, period: f32) -> f32 {
    ((time(ctx) as f32 / period) % 1.0).abs()
}

/// Exponential hover easing driven by `ctx.animate_bool`, cached per widget id.
pub fn hovered_amount(ctx: &Context, id: Id, hovered: bool) -> f32 {
    ctx.animate_bool_with_time(id, hovered, 0.09)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_out_expo(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2.0_f32.powf(-10.0 * t)
    }
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether motion should be suppressed for this process.
pub fn reduced_from_env() -> bool {
    matches!(
        std::env::var("THINK_TANK_REDUCE_MOTION").as_deref(),
        Ok("1") | Ok("true") | Ok("on") | Ok("yes")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_without_overshooting_far() {
        let mut spring = Spring::new(0.0);
        spring.set(100.0);
        let mut peak = 0.0_f32;
        for _ in 0..600 {
            spring.step(1.0 / 120.0, false);
            peak = peak.max(spring.value());
        }
        assert!((spring.value() - 100.0).abs() < 0.01);
        assert!(peak < 112.0, "overshoot too large: {peak}");
    }

    #[test]
    fn reduced_motion_snaps() {
        let mut spring = Spring::new(0.0);
        spring.set(50.0);
        assert!(!spring.step(1.0 / 60.0, true));
        assert_eq!(spring.value(), 50.0);
    }

    #[test]
    fn approach_is_monotonic() {
        let mut a = Approach::new(0.0);
        a.set(1.0);
        let mut last = 0.0;
        for _ in 0..40 {
            a.step(1.0 / 60.0, 0.05, false);
            assert!(a.value() >= last);
            last = a.value();
        }
        assert!(a.value() > 0.99);
    }
}
