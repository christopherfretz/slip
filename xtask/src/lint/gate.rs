//! Lints that keep the gate's inputs what the gate reads (`docs/ci.md`,
//! `docs/wp/WP-213.md` fix round 2).

use super::Violation;
use crate::repo::Repo;
use std::collections::BTreeMap;

/// `case-collisions`: no two tracked paths, or directories of them, that
/// are equal with ASCII case folded. On a case-insensitive checkout (the
/// development host's workspace volume is one) they are one path, so a
/// tracked `.CARGO/config` would be read as `.cargo/config` while git
/// reports it under a name no gate-file pattern names.
pub fn case_collisions(repo: &Repo) -> Vec<Violation> {
    // Every path and every directory above one, by its folded spelling.
    let mut spellings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in repo.files().chain(repo.gitlinks()) {
        let mut at = 0;
        loop {
            let end = path[at..].find('/').map_or(path.len(), |i| at + i);
            let prefix = &path[..end];
            let names = spellings.entry(prefix.to_ascii_lowercase()).or_default();
            if !names.iter().any(|n| n == prefix) {
                names.push(prefix.to_owned());
            }
            if end == path.len() {
                break;
            }
            at = end + 1;
        }
    }
    let mut out = Vec::new();
    for names in spellings.values_mut().filter(|n| n.len() > 1) {
        names.sort();
        let (first, rest) = names.split_first().expect("more than one name");
        for other in rest {
            out.push(Violation::new(
                other.clone(),
                None,
                "case-collisions",
                format!("`{other}` and `{first}` are one path on a case-insensitive file system"),
            ));
        }
    }
    out
}
