//! x0k-plan: the Rust PLAN evaluator (corpora/x0k/decisions/architecture/surfaces/gallowglass-substrate.md).
//!
//! See README.md for scope, parity target, and the differential harness.

pub mod assembler;
pub mod client;
pub mod codec;
pub mod data;
pub mod datum;
pub mod text_parts;
pub mod embed;
pub mod eval;
pub mod jets;
pub mod memo;
pub mod notation;
pub mod pin;
pub mod protocol;
pub mod recorder;
pub mod seed;
pub mod selfhost;
pub mod signature;
#[cfg(feature = "step-trace")]
pub mod trace;
pub mod value;
