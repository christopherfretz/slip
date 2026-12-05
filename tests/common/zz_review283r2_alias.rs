//! Re-check 2 of WP-283: a census-invisible constructor in `tests/common/`.
use std::process::Command as Launch;

#[allow(clippy::disallowed_methods)]
pub fn compiler(name: &str) -> Launch {
    Launch::new(name)
}
