//! Coordinator, worker pool, jobserver client, memory admission and the
//! content-addressed store (`spec/exec.md`).
//!
//! This crate does not link Kiln: what a worker does with an observer is
//! supplied by the caller (`slip_cli`), so the execution machinery is tested
//! with fake work.

#![forbid(unsafe_code)]
#![allow(
    clippy::disallowed_methods,
    reason = "the execution library launches and supervises worker processes"
)]

pub mod admission;
pub mod jobserver;
pub mod pool;
pub mod process;
pub mod progress;
pub mod signals;
pub mod store;
pub mod worker;
