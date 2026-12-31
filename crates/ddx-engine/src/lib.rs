//! Differential diagnosis over SUMO, for research use only.
//!
//! This is not a medical device and gives no medical advice.

pub mod case;
pub mod drugs;
pub mod exclude;
pub mod extract;
pub mod facts;
pub mod matrix;
pub mod next;
pub mod nl2kif;
#[cfg(feature = "prover")]
pub mod prover;
pub mod score;
