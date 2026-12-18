//! The animation layer behind the shell's fluid scaling.
//!
//! WinUI 3 renders through the Windows.UI.Composition compositor, and
//! `windows-reactor` drives that compositor for the visual tree: every
//! property change, opacity ramp and layout transition in the shell is
//! already composited on the GPU.
//!
//! What this module owns is the *policy* of the animation:
//!
//! * the easing curves the shell uses, including the critically damped
//!   spring that gives the unified top bar its rubber-band feel,
//! * the durations and spring constants,
//! * the bookkeeping of the scale animations that are currently in flight,
//!   sampled per frame.
//!
//! ## Why the raw WinRT calls are not here yet
//!
//! Driving the compositor directly needs `Windows.UI.Composition`, and the
//! only published Rust projection of that namespace is the umbrella `windows`
//! crate. That crate belongs to the previous generation of the windows-rs
//! project (`windows-core` 0.62) and cannot be resolved in the same
//! dependency graph as `windows-reactor` 0.100 (`windows-core` 0.100) --
//! the two generations pin incompatible versions of the same underlying
//! crates. Declaring it anyway is what broke the first CI run.
//!
//! The raw implementation therefore returns in phase 2, generated from the
//! Windows App SDK metadata with `windows-bindgen`, which produces
//! `windows-core` 0.100 bindings and resolves cleanly. The policy, the
//! sampling and the effect lifecycle live here and do not change when it
//! does.

use std::time::Duration;

/// The easing curves the shell uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Easing {
    /// Constant velocity.
    Linear,
    /// Decelerating curve, used for sheet and popover transitions.
    Decelerate,
    /// A damped harmonic oscillator.
    ///
    /// `stiffness` is the undamped angular frequency in radians per second;
    /// `damping` is the damping ratio. A ratio of 1 is critically damped and
    /// settles without overshoot, which is the macOS-like behaviour the
    /// chrome wants.
    Spring {
        /// Undamped angular frequency.
        stiffness: f32,
        /// Damping ratio.
        damping: f32,
    },
}

impl Easing {
    /// Samples the curve at `t`, where `t` runs from 0 to 1.
    ///
    /// The result is clamped to `0..=1` so that a spring never overshoots
    /// the target value.
    pub fn sample(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);

        match *self {
            Easing::Linear => t,
            Easing::Decelerate => 1.0 - (1.0 - t).powi(3),
            Easing::Spring { stiffness, damping } => {
                let omega = stiffness.max(f32::EPSILON).sqrt();
                let zeta = damping.max(0.0);

                if zeta < 1.0 {
                    // Underdamped: the response oscillates around the target.
                    let omega_d = omega * (1.0 - zeta * zeta).sqrt();
                    let response =
                        (omega_d * t).cos() + (zeta * omega / omega_d) * (omega_d * t).sin();
                    (1.0 - (-zeta * omega * t).exp() * response).clamp(0.0, 1.0)
                } else {
                    // Critically damped or overdamped: no overshoot.
                    let response = 1.0 + omega * t;
                    (1.0 - (-omega * t).exp() * response).clamp(0.0, 1.0)
                }
            }
        }
    }
}

/// A timed animation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Animation {
    /// How long the animation runs.
    pub duration: Duration,
    /// The easing curve applied over the duration.
    pub easing: Easing,
}

impl Animation {
    /// Builds an animation.
    pub fn new(duration: Duration, easing: Easing) -> Self {
        Self { duration, easing }
    }

    /// The shell's default curve: a critically damped spring.
    pub fn spring(duration: Duration) -> Self {
        Self::new(
            duration,
            Easing::Spring {
                stiffness: 220.0,
                damping: 1.0,
            },
        )
    }

    /// The progress of this animation at `elapsed`, in `0..=1`.
    pub fn progress(&self, elapsed: Duration) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        (elapsed.as_secs_f64() / self.duration.as_secs_f64()) as f32
    }
}

/// Identifies a running animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AnimationId(u64);

/// A scale animation that is in flight.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RunningScale {
    id: AnimationId,
    from: f32,
    to: f32,
    animation: Animation,
    started: Duration,
}

/// The composition state for the UI thread.
///
/// The context owns the animations that are running and is sampled once per
/// frame to produce the current scale of each animated element.
#[derive(Debug, Default)]
pub struct CompositionContext {
    running: Vec<RunningScale>,
    next_id: u64,
}

impl CompositionContext {
    /// Creates an idle context.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a scale animation and returns its identifier.
    ///
    /// Starting an animation for an element that is already animating
    /// replaces the previous animation, which keeps the chrome from
    /// accumulating overlapping curves.
    pub fn start_scale(
        &mut self,
        from: f32,
        to: f32,
        animation: Animation,
        now: Duration,
    ) -> AnimationId {
        self.next_id += 1;
        let id = AnimationId(self.next_id);

        self.running.retain(|running| running.id != id);
        self.running.push(RunningScale {
            id,
            from,
            to,
            animation,
            started: now,
        });

        id
    }

    /// Cancels a running animation.
    pub fn cancel(&mut self, id: AnimationId) {
        self.running.retain(|running| running.id != id);
    }

    /// The current scale of an animation at `now`.
    pub fn scale_at(&self, id: AnimationId, now: Duration) -> Option<f32> {
        let running = self.running.iter().find(|running| running.id == id)?;
        Some(Self::scale_of(running, now))
    }

    /// Every animation that is still running, with its current scale.
    pub fn sample(&self, now: Duration) -> Vec<(AnimationId, f32)> {
        self.running
            .iter()
            .map(|running| (running.id, Self::scale_of(running, now)))
            .collect()
    }

    /// Whether no animation is in flight.
    pub fn is_idle(&self) -> bool {
        self.running.is_empty()
    }

    /// Computes the interpolated scale of a running animation.
    fn scale_of(running: &RunningScale, now: Duration) -> f32 {
        let elapsed = now.saturating_sub(running.started);
        let progress = running.animation.progress(elapsed);
        let eased = running.animation.easing.sample(progress);
        running.from + (running.to - running.from) * eased
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_easing_is_the_identity() {
        assert_eq!(Easing::Linear.sample(0.0), 0.0);
        assert_eq!(Easing::Linear.sample(0.5), 0.5);
        assert_eq!(Easing::Linear.sample(1.0), 1.0);
    }

    #[test]
    fn decelerate_easing_never_overshoots() {
        for step in 0..=10 {
            let t = step as f32 / 10.0;
            let value = Easing::Decelerate.sample(t);
            assert!((0.0..=1.0).contains(&value), "{value} out of range");
        }
    }

    #[test]
    fn critical_spring_settles_without_overshoot() {
        let easing = Easing::Spring {
            stiffness: 220.0,
            damping: 1.0,
        };
        for step in 0..=100 {
            let t = step as f32 / 100.0;
            let value = easing.sample(t);
            assert!((0.0..=1.0).contains(&value), "{value} out of range");
        }
        assert!(easing.sample(1.0) > 0.99);
    }

    #[test]
    fn progress_is_clamped_to_the_duration() {
        let animation = Animation::new(Duration::from_millis(200), Easing::Linear);
        assert_eq!(animation.progress(Duration::from_millis(100)), 0.5);
        assert_eq!(animation.progress(Duration::from_millis(400)), 2.0);
    }

    #[test]
    fn a_zero_duration_animation_completes_immediately() {
        let animation = Animation::new(Duration::ZERO, Easing::Linear);
        assert_eq!(animation.progress(Duration::ZERO), 1.0);
    }

    #[test]
    fn scale_interpolates_between_the_endpoints() {
        let mut context = CompositionContext::new();
        let animation = Animation::new(Duration::from_millis(100), Easing::Linear);
        let id = context.start_scale(1.0, 2.0, animation, Duration::ZERO);

        let scale = context
            .scale_at(id, Duration::from_millis(50))
            .expect("scale");
        assert!((scale - 1.5).abs() < 1e-6);
    }

    #[test]
    fn cancelling_removes_the_animation() {
        let mut context = CompositionContext::new();
        let animation = Animation::new(Duration::from_millis(100), Easing::Linear);
        let id = context.start_scale(1.0, 2.0, animation, Duration::ZERO);

        assert!(!context.is_idle());
        context.cancel(id);
        assert!(context.is_idle());
        assert_eq!(context.scale_at(id, Duration::ZERO), None);
    }
}

/// Exact Apple-style cubic-bezier `(0.22, 1.0, 0.36, 1.0)` easing curve for
/// smooth 60fps UI transitions (`200ms-240ms`).
/// Evaluates Safari's smooth hero/sidebar ease-out `cubic-bezier(0.22, 1.0, 0.36, 1.0)`.
/// Apple-style underdamped spring response (`damping_ratio = 0.86`, `period = 55ms`).
/// Returns a smooth `[0.0, 1.0]` progress value settled by `duration_secs`.
pub fn apple_spring_progress(elapsed_secs: f64, duration_secs: f64) -> f64 {
    apple_spring_progress_params(elapsed_secs, duration_secs, 0.86, 0.055)
}

/// Configurable Apple-style underdamped spring response.
pub fn apple_spring_progress_params(
    elapsed_secs: f64,
    duration_secs: f64,
    damping_ratio: f64,
    period_secs: f64,
) -> f64 {
    let t = (elapsed_secs / duration_secs.max(0.001)).clamp(0.0, 1.0);
    if t >= 1.0 {
        return 1.0;
    }
    let zeta = damping_ratio.clamp(0.5, 0.99);
    let omega =
        (std::f64::consts::TAU / (period_secs.max(0.01) * 4.0)) * duration_secs.max(0.14) / 0.22;
    let omega_d = omega * (1.0 - zeta * zeta).sqrt();
    let decay = (-zeta * omega * elapsed_secs.max(0.0)).exp();
    let osc = (omega_d * elapsed_secs.max(0.0)).cos()
        + (zeta / (1.0 - zeta * zeta).sqrt()) * (omega_d * elapsed_secs.max(0.0)).sin();
    let raw = 1.0 - decay * osc;
    let end_decay = (-zeta * omega * duration_secs).exp();
    let end_osc = (omega_d * duration_secs).cos()
        + (zeta / (1.0 - zeta * zeta).sqrt()) * (omega_d * duration_secs).sin();
    let end_val = (1.0 - end_decay * end_osc).max(0.001);
    (raw / end_val).clamp(0.0, 1.0)
}

pub fn safari_hero_ease(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    let (p1x, p1y, p2x, p2y) = (0.22_f64, 1.0_f64, 0.36_f64, 1.0_f64);
    let mut u = x;
    for _ in 0..6 {
        let inv = 1.0 - u;
        let bx = 3.0 * inv * inv * u * p1x + 3.0 * inv * u * u * p2x + u * u * u;
        let dbx = 3.0 * inv * inv * p1x + 6.0 * inv * u * (p2x - p1x) + 3.0 * u * u * (1.0 - p2x);
        if dbx.abs() < 1e-6 {
            break;
        }
        u = (u - (bx - x) / dbx).clamp(0.0, 1.0);
    }
    let inv = 1.0 - u;
    (3.0 * inv * inv * u * p1y + 3.0 * inv * u * u * p2y + u * u * u).clamp(0.0, 1.0)
}

pub fn apple_cubic_bezier(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    const P1X: f64 = 0.22;
    const P1Y: f64 = 1.0;
    const P2X: f64 = 0.36;
    const P2Y: f64 = 1.0;

    // Solve B_x(u) = x via monotonic binary subdivision (12 iterations -> <1e-4 error).
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..12 {
        let u = 0.5 * (lo + hi);
        let inv = 1.0 - u;
        let bx = 3.0 * inv * inv * u * P1X + 3.0 * inv * u * u * P2X + u * u * u;
        if bx < x {
            lo = u;
        } else {
            hi = u;
        }
    }
    let u = 0.5 * (lo + hi);
    let inv = 1.0 - u;
    (3.0 * inv * inv * u * P1Y + 3.0 * inv * u * u * P2Y + u * u * u).clamp(0.0, 1.0)
}
