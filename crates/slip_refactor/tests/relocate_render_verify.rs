//! The cases of `relocate_render.rs`, with `slip verify` run on every converged image
//! (`docs/wp/WP-220.md`, part 2). A plan the fold converges on that verify does not
//! accept fails its case, unless `relocate_render.p1` pins it: class `P1` (verify rejects
//! the image) or `I` (verify cannot decide). A target of its own, so that
//! `relocate_render` keeps its cost; whether the gate runs it is the coordinator's call.

#[path = "relocate_render.rs"]
mod cases;
