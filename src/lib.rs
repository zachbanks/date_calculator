//! Core library for `date_calculator`: parsing human-readable date
//! expressions and computing human-readable differences between dates.
//!
//! Split out from `main.rs` so the parsing and arithmetic logic can be
//! unit tested and doc tested directly, independent of the CLI layer.

pub mod cli;
pub mod config;
pub mod date_expr;
pub mod duration;
