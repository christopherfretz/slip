//! The `targets` lint (`spec/harness.md` §3): `bench/targets.toml`, the
//! breadth target registry, parses, and every policy file it names parses
//! (`crate::corpus::targets::check`). A repository without the registry has
//! nothing to check.

use super::Violation;
use crate::corpus::targets::{self, REGISTRY};
use crate::repo::Repo;

/// `targets`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let Some(text) = repo.read(REGISTRY) else { return Vec::new() };
    targets::check(&text, &|rel| repo.read(rel))
        .into_iter()
        .map(|p| Violation::new(REGISTRY, Some(p.line), "targets", p.message))
        .collect()
}
