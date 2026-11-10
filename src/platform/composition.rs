//! The `Windows.UI.Composition` animation layer.
//!
//! WinUI 3 renders through the Windows.UI.Composition compositor, which is
//! what gives the shell its hardware accelerated, frame accurate animation.
//! This module owns the two pieces of that layer the shell needs today:
//!
//! * a [`CompositionContext`] that holds the [`Compositor`] for the UI
//!   thread, and
//! * a spring-like scale animation helper used for the fluid scaling that
//!   makes the shell feel like a native macOS application.
//!
//! Attaching a composition visual to a *WinUI* element needs
//! `Microsoft.UI.Xaml.Media.Composition.ElementCompositionPreview`, which
//! lives in the Windows App SDK namespace rather than the OS namespace. That
//! projection is not published for Rust today, so element level attachment
//! is the phase 2 seam: the visual tree, the animator and the animation
//! itself are all already in place here, only the last hop is missing.

use windows::Foundation::Numerics::Vector3;
use windows::Foundation::TimeSpan;
use windows::UI::Composition::{Compositor, SpriteVisual, Vector3KeyFrameAnimation};

use windows::core::HSTRING;

/// The composition property that carries the scale of a visual.
const SCALE_PROPERTY: &str = "Scale";

/// Owns the compositor for a UI thread.
pub struct CompositionContext {
    compositor: Compositor,
}

impl CompositionContext {
    /// Creates a compositor on the calling thread.
    ///
    /// The calling thread must be the UI thread with its apartment
    /// initialised; `windows-reactor` guarantees that for the thread that
    /// renders the view tree.
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            compositor: Compositor::new()?,
        })
    }

    /// The underlying compositor.
    pub fn compositor(&self) -> &Compositor {
        &self.compositor
    }

    /// Creates a sprite visual that the shell can animate.
    pub fn create_visual(&self) -> windows::core::Result<SpriteVisual> {
        Ok(self.compositor.create_sprite_visual()?)
    }

    /// Builds a scale animation from `from` to `to`.
    ///
    /// The animation is not started; pass it to
    /// [`CompositionContext::animate_scale`] or to
    /// `SpriteVisual::start_animation` directly.
    pub fn scale_animation(
        &self,
        from: Vector3,
        to: Vector3,
        duration_milliseconds: u32,
    ) -> windows::core::Result<Vector3KeyFrameAnimation> {
        let animation = Vector3KeyFrameAnimation::new()?;
        animation.insert_key_frame(0.0, from)?;
        animation.insert_key_frame(1.0, to)?;
        animation.set_duration(TimeSpan {
            Duration: i64::from(duration_milliseconds) * 10_000,
        })?;
        Ok(animation)
    }

    /// Starts a scale animation on `visual`.
    pub fn animate_scale(
        &self,
        visual: &SpriteVisual,
        from: Vector3,
        to: Vector3,
        duration_milliseconds: u32,
    ) -> windows::core::Result<()> {
        let animation = self.scale_animation(from, to, duration_milliseconds)?;
        visual.start_animation(&HSTRING::from(SCALE_PROPERTY), &animation)?;
        Ok(())
    }
}

/// Builds the scale vector for a uniform factor.
pub fn uniform_scale(factor: f32) -> Vector3 {
    Vector3 {
        X: factor,
        Y: factor,
        Z: 1.0,
    }
}
