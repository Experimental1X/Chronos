//! Platform services: process setup, the composition layer, and the seams
//! that the rest of the crate uses to reach Windows.
//!
//! | Module | Responsibility |
//! |--------|----------------|
//! | [`runtime`] | Process-wide setup that must run before the WinUI thread |
//! | [`composition`] | The `Windows.UI.Composition` animation layer |

pub mod composition;
pub mod runtime;
