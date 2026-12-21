//! Centralized macOS 27 Safari "Golden Gate" motion presets and GPU easing curves.
//!
//! Every transition in Chronos Navi (toolbar pills, chrome tint crossfades,
//! floating popovers, Sidebar & Split View snapshot bridge, Tab Overview hero
//! zoom, Start Page, Downloads bounce, and Navi Settings) draws its timing and
//! curve parameters from this module and automatically honors the global
//! `Reduce Motion` preference.

use std::time::Duration;

/// Snappy spring preset for buttons, pills, switches, and micro-pops.
pub const SPRING_SNAPPY_DAMPING: f64 = 0.76;
pub const SPRING_SNAPPY_PERIOD_SECS: f64 = 0.055;
pub const SPRING_SNAPPY_DURATION_MS: u64 = 180;

/// Fluid curve preset for Sidebar, Split View, and Tab Overview hero zoom.
pub const SPRING_FLUID_DURATION_MS: u64 = 230;
pub const SPRING_FLUID_DURATION_SECS: f64 = 0.230;

/// Popover open / close curve presets (Golden Gate 220ms open / 130ms close).
pub const SPRING_POPOVER_OPEN_MS: u64 = 220;
pub const SPRING_POPOVER_OPEN_SECS: f64 = 0.220;
pub const SPRING_POPOVER_CLOSE_MS: u64 = 130;
pub const SPRING_POPOVER_CLOSE_SECS: f64 = 0.130;

/// Tab Overview hero zoom duration (240ms cubic-bezier(0.16, 1.0, 0.3, 1.0)).
pub const TAB_OVERVIEW_HERO_MS: u64 = 240;
pub const TAB_OVERVIEW_HERO_SECS: f64 = 0.240;

/// Crossfade preset for chrome tints, wallpapers, pane swaps, and hover glows.
pub const EASE_CROSSFADE_MS: u64 = 240;
pub const EASE_CROSSFADE_SECS: f64 = 0.240;
pub const EASE_SETTINGS_OPEN_MS: u64 = 180;
pub const EASE_SETTINGS_CLOSE_MS: u64 = 120;
pub const EASE_SETTINGS_PANE_MS: u64 = 140;
pub const EASE_SUGGESTIONS_MS: u64 = 190;
pub const DOWNLOAD_BOUNCE_MS: u64 = 260;

/// Reduced-motion crossfade duration when `Reduce Motion` is enabled.
pub const REDUCE_MOTION_MS: u64 = 100;
pub const REDUCE_MOTION_SECS: f64 = 0.100;

/// Evaluates a standard CSS / CoreAnimation cubic-bezier curve `(p1x, p1y, p2x, p2y)`
/// at normalized time `t` in `0.0..=1.0` using Newton-Raphson iteration.
pub fn cubic_bezier(p1x: f64, p1y: f64, p2x: f64, p2y: f64, t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }

    let sample_x = |u: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1x + 3.0 * inv * u * u * p2x + u * u * u
    };
    let sample_dx = |u: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * p1x + 6.0 * inv * u * (p2x - p1x) + 3.0 * u * u * (1.0 - p2x)
    };
    let sample_y = |u: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1y + 3.0 * inv * u * u * p2y + u * u * u
    };

    let mut u = x;
    for _ in 0..6 {
        let err = sample_x(u) - x;
        if err.abs() < 1e-5 {
            break;
        }
        let d = sample_dx(u);
        if d.abs() < 1e-6 {
            break;
        }
        u = (u - err / d).clamp(0.0, 1.0);
    }
    sample_y(u)
}

/// Evaluates `SPRING_SNAPPY` (`DampingRatio = 0.76`, `Period = 55ms`).
pub fn spring_snappy(elapsed_secs: f64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return (elapsed_secs / REDUCE_MOTION_SECS).clamp(0.0, 1.0);
    }
    crate::platform::composition::apple_spring_progress_params(
        elapsed_secs,
        SPRING_SNAPPY_DURATION_MS as f64 / 1000.0,
        SPRING_SNAPPY_DAMPING,
        SPRING_SNAPPY_PERIOD_SECS,
    )
}

/// Evaluates `SPRING_FLUID` (`CubicBezier(0.22, 1.0, 0.36, 1.0)`, `230ms`).
pub fn spring_fluid(elapsed_secs: f64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return if elapsed_secs >= REDUCE_MOTION_SECS {
            1.0
        } else {
            (elapsed_secs / REDUCE_MOTION_SECS).clamp(0.0, 1.0)
        };
    }
    let t = (elapsed_secs / SPRING_FLUID_DURATION_SECS).clamp(0.0, 1.0);
    cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// Evaluates `SPRING_POPOVER` open (`CubicBezier(0.16, 1.0, 0.3, 1.0)`, `240ms`).
pub fn spring_popover_open(elapsed_secs: f64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return (elapsed_secs / REDUCE_MOTION_SECS).clamp(0.0, 1.0);
    }
    let t = (elapsed_secs / SPRING_POPOVER_OPEN_SECS).clamp(0.0, 1.0);
    cubic_bezier(0.16, 1.0, 0.30, 1.0, t)
}

/// Evaluates the Tab Overview Hero Zoom (`CubicBezier(0.16, 1.0, 0.3, 1.0)`, `240ms`).
pub fn tab_overview_hero(elapsed_secs: f64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return (elapsed_secs / REDUCE_MOTION_SECS).clamp(0.0, 1.0);
    }
    let t = (elapsed_secs / TAB_OVERVIEW_HERO_SECS).clamp(0.0, 1.0);
    cubic_bezier(0.16, 1.0, 0.30, 1.0, t)
}

/// Evaluates `SPRING_POPOVER` close (`CubicBezier(0.4, 0.0, 1.0, 1.0)`, `130ms`).
pub fn spring_popover_close(elapsed_secs: f64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return (elapsed_secs / 0.08).clamp(0.0, 1.0);
    }
    let t = (elapsed_secs / SPRING_POPOVER_CLOSE_SECS).clamp(0.0, 1.0);
    cubic_bezier(0.40, 0.0, 1.0, 1.0, t)
}

/// Evaluates `EASE_CROSSFADE` (`CubicBezier(0.25, 0.1, 0.25, 1.0)`) for a given duration.
pub fn ease_crossfade(elapsed_secs: f64, duration_secs: f64, reduce_motion: bool) -> f64 {
    let dur = if reduce_motion {
        REDUCE_MOTION_SECS.min(duration_secs.max(0.05))
    } else {
        duration_secs.max(0.01)
    };
    let t = (elapsed_secs / dur).clamp(0.0, 1.0);
    cubic_bezier(0.25, 0.1, 0.25, 1.0, t)
}

/// Returns the vertical pixel offset (`-4 -> +3 -> 0` over `260ms`) for the
/// Safari-style toolbar Downloads icon bounce when a download begins.
pub fn download_bounce_y(elapsed_secs: f64, reduce_motion: bool) -> f64 {
    if reduce_motion || elapsed_secs <= 0.0 || elapsed_secs >= (DOWNLOAD_BOUNCE_MS as f64 / 1000.0)
    {
        return 0.0;
    }
    let t = (elapsed_secs / (DOWNLOAD_BOUNCE_MS as f64 / 1000.0)).clamp(0.0, 1.0);
    if t < 0.35 {
        let k = cubic_bezier(0.16, 1.0, 0.30, 1.0, t / 0.35);
        lerp(0.0, -4.0, k)
    } else if t < 0.72 {
        let k = cubic_bezier(0.22, 1.0, 0.36, 1.0, (t - 0.35) / 0.37);
        lerp(-4.0, 3.0, k)
    } else {
        let k = cubic_bezier(0.22, 1.0, 0.36, 1.0, (t - 0.72) / 0.28);
        lerp(3.0, 0.0, k)
    }
}

/// Returns the effective animation duration respecting `reduce_motion`.
pub fn effective_duration(normal_ms: u64, reduce_motion: bool) -> Duration {
    Duration::from_millis(if reduce_motion {
        REDUCE_MOTION_MS.min(normal_ms)
    } else {
        normal_ms
    })
}

/// Linear interpolation between `a` and `b`.
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// Linear interpolation for an 8-bit color channel.
pub fn lerp_u8(a: u8, b: u8, t: f64) -> u8 {
    lerp(a as f64, b as f64, t).round().clamp(0.0, 255.0) as u8
}

/// Smoothly interpolates an RGB triple for live chrome tinting crossfades.
pub fn lerp_rgb(from: (u8, u8, u8), to: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    (
        lerp_u8(from.0, to.0, t),
        lerp_u8(from.1, to.1, t),
        lerp_u8(from.2, to.2, t),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_gate_curves_start_at_zero_and_settle_at_one() {
        assert!((spring_fluid(0.0, false) - 0.0).abs() < 1e-6);
        assert!((spring_fluid(SPRING_FLUID_DURATION_SECS, false) - 1.0).abs() < 1e-6);
        assert!((spring_popover_open(0.0, false) - 0.0).abs() < 1e-6);
        assert!((spring_popover_open(SPRING_POPOVER_OPEN_SECS, false) - 1.0).abs() < 1e-6);
        assert!((spring_popover_close(SPRING_POPOVER_CLOSE_SECS, false) - 1.0).abs() < 1e-6);
        let cf = ease_crossfade(EASE_CROSSFADE_SECS, EASE_CROSSFADE_SECS, false);
        assert!((cf - 1.0).abs() < 1e-6);
    }

    #[test]
    fn reduce_motion_settles_within_100ms() {
        assert!((spring_fluid(REDUCE_MOTION_SECS, true) - 1.0).abs() < 1e-6);
        assert!((download_bounce_y(0.05, true) - 0.0).abs() < 1e-6);
    }
}

/// Evaluates a damped harmonic spring (`DampingRatio < 1.0`, `Period` in seconds)
/// matching WinUI 3 `CreateSpringVector3Animation` / Apple Golden Gate spring physics.
pub fn damped_spring(
    elapsed_secs: f64,
    damping_ratio: f64,
    period_secs: f64,
    reduce_motion: bool,
) -> f64 {
    if reduce_motion {
        return (elapsed_secs / REDUCE_MOTION_SECS).clamp(0.0, 1.0);
    }
    let t = elapsed_secs.max(0.0);
    let zeta = damping_ratio.clamp(0.45, 0.99);
    let omega = std::f64::consts::TAU / period_secs.max(0.02);
    let omega_d = omega * (1.0 - zeta * zeta).sqrt();
    let decay = (-zeta * omega * t).exp();
    let sin_coeff = zeta / (1.0 - zeta * zeta).sqrt();
    let val = 1.0 - decay * ((omega_d * t).cos() + sin_coeff * (omega_d * t).sin());
    val.clamp(0.0, 1.04)
}
