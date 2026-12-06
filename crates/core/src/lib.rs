//! `datekit-core`: parsing human-readable date expressions and computing
//! human-readable differences between dates.
//!
//! A pure library: no I/O and no clock reads. The caller always passes
//! the reference time. Shared by the `dcalc` CLI and the `countdown`
//! server.

pub mod alert;
pub mod calc;
pub mod date_expr;
pub mod duration;
pub mod quick_add;
pub mod repeat;
pub mod zone;
