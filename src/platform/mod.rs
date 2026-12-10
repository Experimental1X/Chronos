//! Platform services: process setup, the composition layer, and the seams
//! that the rest of the crate uses to reach Windows.
//!
//! | Module | Responsibility |
//! |--------|----------------|
//! | [`runtime`] | Process-wide setup that must run before the WinUI thread |
//! | [`composition`] | The `Windows.UI.Composition` animation layer |
//! | [`security`] | DPAPI, Windows Credential Manager, and Windows Hello |

pub mod composition;
pub mod runtime;
pub mod security;
