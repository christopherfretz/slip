//! The `metered` lint (`spec/harness.md` §3, §3.2 and §3.3; WP-235,
//! WP-265, design 265r): the kernels behind the digest and inclusion cost
//! meters are the reviewed ones, and they are what their crates compile.
//!
//! The meter's boundary is a type: the guarded data sits in private fields
//! of the types of two kernel files, so the compiler refuses an uncounted
//! read written anywhere else. What the compiler cannot see is whether the
//! kernel is still the reviewed text, and whether its crate compiles it.
//! That is all this lint holds, in three clauses:
//! 1. each kernel file has its pinned BLAKE3 digest ([`KERNELS`]);
//! 2. its crate's `src/lib.rs` mounts it with one bare `mod <name>;` (no
//!    attribute, no visibility, inside no block), and its `Cargo.toml`
//!    keeps `src/lib.rs` as the crate root;
//! 3. no `.rs` file under `crates/` or `xtask/` holds an `extern crate`
//!    item, which could rename a crate root to `std` under a kernel.
//!
//! It reads Rust only as adjacent tokens of [`super::rust_tokens`]; it
//! matches no field, type or method name.

use slip_model::hash::content_digest;

use super::Violation;
use super::manifest;
use super::rust_tokens::{Token, tokens};
use crate::repo::Repo;

const LINT: &str = "metered";

/// One kernel: a file of a crate, mounted as a module of its crate root.
struct Kernel {
    /// The crate's directory, relative to the repository root.
    krate: &'static str,
    /// The module name; the file is `<krate>/src/<name>.rs`.
    name: &'static str,
    /// The BLAKE3 digest of the reviewed file, lowercase hex.
    blake3: &'static str,
}

/// The kernels (`spec/harness.md` §3.3). A change to a kernel, or to this
/// table, is reviewed against the kernel rules of §3.3 by an independent
/// reviewer before it merges.
const KERNELS: &[Kernel] = &[
    Kernel {
        krate: "crates/slip_digest",
        name: "metered",
        blake3: "a946f30a12c1181d5473eb0c968bda1b193d38212aa8a29e04aab15b12487ec5",
    },
    Kernel {
        krate: "crates/slip_kiln",
        name: "metered_record",
        blake3: "42811225e1bc529f46109f7c8f264d49b90f17dc26da90a41876e76246ef176c",
    },
];

/// `metered`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for k in KERNELS {
        let lib = format!("{}/src/lib.rs", k.krate);
        if !repo.is_file(&lib) {
            continue;
        }
        pinned(repo, k, &mut out);
        mounted(repo, k, &lib, &mut out);
        crate_root(repo, k, &mut out);
    }
    for rel in repo
        .files()
        .filter(|f| f.starts_with("crates/") || f.starts_with("xtask/"))
        .filter(|f| std::path::Path::new(f).extension().is_some_and(|e| e == "rs"))
    {
        let Some(text) = repo.read(rel) else { continue };
        let toks = tokens(&text);
        for w in toks.windows(2) {
            if w[0].text == "extern" && w[1].text == "crate" {
                out.push(Violation::new(
                    rel,
                    Some(w[0].line),
                    LINT,
                    "an `extern crate` item can rename a crate root under a kernel",
                ));
            }
        }
    }
    out
}

/// Clause 1: the kernel file is listed and its bytes are the pinned ones.
fn pinned(repo: &Repo, k: &Kernel, out: &mut Vec<Violation>) {
    let file = format!("{}/src/{}.rs", k.krate, k.name);
    let bytes =
        if repo.is_file(&file) { std::fs::read(repo.root().join(&file)).ok() } else { None };
    let Some(bytes) = bytes else {
        out.push(Violation::new(file, None, LINT, "kernel file missing"));
        return;
    };
    let got = content_digest(&bytes).to_string();
    if got != k.blake3 {
        out.push(Violation::new(
            file,
            None,
            LINT,
            format!(
                "kernel changed: BLAKE3 {got}, pinned {}; review it against \
                 spec/harness.md §3.3 and re-pin",
                k.blake3
            ),
        ));
    }
}

/// Clause 2: `lib.rs` mounts the kernel once, with a bare `mod <name>;` at
/// the top level of the file, not as its first item.
fn mounted(repo: &Repo, k: &Kernel, lib: &str, out: &mut Vec<Violation>) {
    let Some(text) = repo.read(lib) else {
        out.push(Violation::new(lib, None, LINT, format!("mounts `{}` 0 times", k.name)));
        return;
    };
    let toks = tokens(&text);
    let mut depth = 0usize;
    let mut found: Vec<(usize, usize)> = Vec::new(); // (token index, depth)
    for (i, t) in toks.iter().enumerate() {
        match t.text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.saturating_sub(1),
            "mod" if toks.get(i + 1).is_some_and(|n| n.text == k.name) => found.push((i, depth)),
            _ => {}
        }
    }
    if found.len() != 1 {
        out.push(Violation::new(
            lib,
            None,
            LINT,
            format!("mounts `{}` {} times", k.name, found.len()),
        ));
        return;
    }
    let (i, depth) = found[0];
    let before = i.checked_sub(1).map(|b| toks[b].text);
    let bare = depth == 0
        && toks.get(i + 2).is_some_and(|t: &Token<'_>| t.text == ";")
        && matches!(before, Some(";" | "}"));
    if !bare {
        out.push(Violation::new(
            lib,
            Some(toks[i].line),
            LINT,
            format!("the kernel `{0}` is mounted by one bare `mod {0};`", k.name),
        ));
    }
}

/// Clause 2: the crate's manifest keeps `src/lib.rs` as its root.
fn crate_root(repo: &Repo, k: &Kernel, out: &mut Vec<Violation>) {
    let manifest_path = format!("{}/Cargo.toml", k.krate);
    if !repo.is_file(&manifest_path) {
        return;
    }
    let Some(text) = repo.read(&manifest_path) else { return };
    let (_, entries) = manifest::parse(&text);
    for e in entries.iter().filter(|e| e.table == "lib" && e.key == "path") {
        out.push(Violation::new(
            manifest_path.as_str(),
            Some(e.line),
            LINT,
            "the kernel's crate root is `src/lib.rs`",
        ));
    }
}
