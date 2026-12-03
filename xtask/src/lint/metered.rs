//! The `metered` lint (`spec/harness.md` §3, WP-235 FR2 FU-3, WP-265): the
//! metered views behind the work counters of the cost guards cannot be
//! bypassed.
//!
//! Each listed file keeps all of its metered types in one private inline module
//! enforced as an **allowlist** (using `rust_tokens`, no second Rust reader):
//! - the file has exactly one private inline `mod <module> { … }` (if it names
//!   any of its metered types);
//! - every struct in the module is listed, and every field of every struct
//!   carries no visibility modifier (strictly private, blocking cross-file,
//!   macro and destructuring reads outside the module);
//! - no `use … as` renames, no `pub use` re-exports, and no `type` aliases
//!   (outside trait `impl` associated types) appear in the module;
//! - no nested `mod`, `macro_rules!`, `trait`, `enum`, `union`, `const`,
//!   `static`, `extern`, `unsafe`, unlisted free functions, or unlisted macro
//!   invocations appear in the module (at top level or inside function bodies);
//! - only allowlisted `#[derive(…)]` traits (`Debug`, `Clone`, `Copy`,
//!   `PartialEq`, `Eq`) may appear in the module;
//! - every `impl` in the module matches an allowlisted `(trait, type)` pair
//!   (every type in the module counts, including `MeteredSlice` and
//!   `MeteredIter`);
//! - every `IntoIterator` impl names the module's metered iterator in
//!   `type IntoIter = …`, and every `fn iter` / `fn metered_iter` returns it;
//! - a guarded field is named inside an `impl` only in that `impl`'s
//!   allowlisted methods (checked across both parameters and body);
//! - outside the module, the file reads none of the guarded fields (`.field`
//!   not followed by `(`) and defines no `struct` or `impl` for any metered
//!   type.

use super::Violation;
use super::rust_tokens::{Token, tokens};
use crate::repo::Repo;

const LINT: &str = "metered";

/// Allowed `#[derive(…)]` traits inside a metered module.
const ALLOWED_DERIVES: &[&str] = &["Debug", "Clone", "Copy", "PartialEq", "Eq"];

/// Keywords that cannot appear inside function bodies of a metered module
/// (prevents hiding `impl`, `type`, `use … as`, `mod`, `macro_rules!`, etc.
/// inside an allowlisted method).
const FORBIDDEN_IN_FN_BODY: &[&str] = &[
    "impl",
    "type",
    "use",
    "mod",
    "macro_rules",
    "struct",
    "trait",
    "enum",
    "union",
    "fn",
    "unsafe",
];

/// Allowed shape of an `impl` block inside a metered module.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TraitSpec {
    Inherent,
    Default,
    Iterator,
    IntoIterator,
    IndexUsize,
}

/// One allowlisted `impl` block inside a metered module.
struct AllowedImpl {
    trait_spec: TraitSpec,
    for_type: &'static str,
    allow_ref: bool,
    allow_val: bool,
    /// Methods in this `impl` permitted to name guarded fields.
    methods: &'static [&'static str],
}

/// One file with metered views.
struct Metered {
    /// The file, relative to the repository root.
    path: &'static str,
    /// The private inline module that holds the metered types.
    module: &'static str,
    /// Every type defined in the module (all types count).
    types: &'static [&'static str],
    /// Guarded fields of its types.
    fields: &'static [&'static str],
    /// The module's metered iterator type name.
    iter_type: &'static str,
    /// Allowlisted `impl` blocks inside the module.
    allowed_impls: &'static [AllowedImpl],
    /// Allowlisted free functions inside the module.
    allowed_free_fns: &'static [&'static str],
}

/// The files with metered views and their allowlists.
const METERED: &[Metered] = &[
    Metered {
        path: "crates/slip_digest/src/units.rs",
        module: "chain_list",
        types: &["ChainList"],
        fields: &["items", "visits"],
        iter_type: "WorkIter",
        allowed_impls: &[
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "ChainList",
                allow_ref: false,
                allow_val: true,
                methods: &["new", "push", "len", "iter", "take_visits", "finish"],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IntoIterator,
                for_type: "ChainList",
                allow_ref: true,
                allow_val: false,
                methods: &[],
            },
        ],
        allowed_free_fns: &[],
    },
    Metered {
        path: "crates/slip_digest/src/walk.rs",
        module: "metered",
        types: &["WorkStack", "WorkIter"],
        fields: &["buf", "visits", "inner"],
        iter_type: "WorkIter",
        allowed_impls: &[
            AllowedImpl {
                trait_spec: TraitSpec::Default,
                for_type: "WorkStack",
                allow_ref: false,
                allow_val: true,
                methods: &[],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "WorkStack",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    "empty",
                    "with_capacity",
                    "new",
                    "push",
                    "pop",
                    "extend",
                    "clear",
                    "len",
                    "is_empty",
                    "capacity",
                    "iter",
                    "take_visits",
                    "into_vec",
                ],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Iterator,
                for_type: "WorkIter",
                allow_ref: false,
                allow_val: true,
                methods: &["next"],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IntoIterator,
                for_type: "WorkStack",
                allow_ref: true,
                allow_val: false,
                methods: &[],
            },
        ],
        allowed_free_fns: &["metered_iter"],
    },
    Metered {
        path: "crates/slip_kiln/src/inclusions.rs",
        module: "metered",
        types: &["MeteredSlice", "MeteredIter", "MeteredRecord"],
        fields: &["inner", "slice", "steps"],
        iter_type: "MeteredIter",
        allowed_impls: &[
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "MeteredSlice",
                allow_ref: false,
                allow_val: true,
                methods: &["bump", "len", "is_empty", "get", "iter"],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IndexUsize,
                for_type: "MeteredSlice",
                allow_ref: false,
                allow_val: true,
                methods: &["index"],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Iterator,
                for_type: "MeteredIter",
                allow_ref: false,
                allow_val: true,
                methods: &["next"],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IntoIterator,
                for_type: "MeteredSlice",
                allow_ref: true,
                allow_val: true,
                methods: &[],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "MeteredRecord",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    "new",
                    "bump",
                    "slice",
                    "incs",
                    "conds",
                    "defs",
                    "undefs",
                    "stack_events",
                    "onces",
                    "images",
                    "skipped_inclusions",
                    "reads",
                    "def",
                    "cond",
                    "inclusion_of",
                    "enclosing",
                ],
            },
        ],
        allowed_free_fns: &[],
    },
];

fn is_ident(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b == b'_' || b.is_ascii_alphabetic() || b >= 0x80)
}

/// Index of the closing delimiter matching `toks[open]` (`{`, `(`, or `[`).
fn skip_delim(toks: &[Token<'_>], open: usize) -> usize {
    let (o, c) = match toks.get(open).map(|t| t.text) {
        Some("{") => ("{", "}"),
        Some("(") => ("(", ")"),
        Some("[") => ("[", "]"),
        _ => return open,
    };
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate().skip(open) {
        if t.text == o {
            depth += 1;
        } else if t.text == c {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
    }
    toks.len()
}

/// Index of the `>` matching `toks[open]` (`<`), skipping nested `(...)`,
/// `[...]`, `{...}`, and treating `->` as an arrow rather than a closing `>`.
fn skip_angles(toks: &[Token<'_>], open: usize) -> usize {
    if toks.get(open).map(|t| t.text) != Some("<") {
        return open;
    }
    let mut depth = 0usize;
    let mut i = open;
    while i < toks.len() {
        match toks[i].text {
            "(" | "[" | "{" => i = skip_delim(toks, i) + 1,
            "-" if toks.get(i + 1).map(|t| t.text) == Some(">") => i += 2,
            "<" => {
                depth += 1;
                i += 1;
            }
            ">" => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    toks.len()
}

/// Advance past any `#[…]` / `#![…]` attributes starting at `i`, checking any
/// `#[derive(…)]` against [`ALLOWED_DERIVES`].
fn skip_attrs(
    toks: &[Token<'_>],
    mut i: usize,
    limit: usize,
    module: &str,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    while i < limit && toks[i].text == "#" {
        let bracket = if toks.get(i + 1).map(|t| t.text) == Some("!") { i + 2 } else { i + 1 };
        if toks.get(bracket).map(|t| t.text) != Some("[") {
            break;
        }
        let end = skip_delim(toks, bracket).min(limit);
        // Check `#[derive(...)]`.
        if toks.get(bracket + 1).map(|t| t.text) == Some("derive")
            && toks.get(bracket + 2).map(|t| t.text) == Some("(")
        {
            let p_open = bracket + 2;
            let p_close = skip_delim(toks, p_open).min(end);
            let mut j = p_open + 1;
            while j < p_close {
                if toks[j].text == "," {
                    j += 1;
                    continue;
                }
                let start = j;
                while j < p_close && toks[j].text != "," {
                    j += 1;
                }
                let path: String = toks[start..j].iter().map(|t| t.text).collect();
                if j == start + 1 && ALLOWED_DERIVES.contains(&toks[start].text) {
                    continue;
                }
                out.push((
                    Some(toks[start].line),
                    format!("disallowed `#[derive({path})]` inside `mod {module}`"),
                ));
            }
        }
        i = end + 1;
    }
    i
}

/// If `toks[i]` is `pub` (with optional `(...)`), returns `(Some(line), next)`.
fn parse_visibility(toks: &[Token<'_>], i: usize, limit: usize) -> (Option<usize>, usize) {
    if i < limit && toks[i].text == "pub" {
        let line = toks[i].line;
        if i + 1 < limit && toks[i + 1].text == "(" {
            let end = skip_delim(toks, i + 1).min(limit);
            (Some(line), end + 1)
        } else {
            (Some(line), i + 1)
        }
    } else {
        (None, i)
    }
}

/// Find the index of `;` at bracket depth 0 within `toks[start..limit]`.
fn find_semi(toks: &[Token<'_>], mut i: usize, limit: usize) -> usize {
    while i < limit {
        match toks[i].text {
            ";" => return i,
            "{" | "(" | "[" => i = skip_delim(toks, i) + 1,
            _ => i += 1,
        }
    }
    limit
}

/// Skip an unknown/disallowed item to the token after its `;` or `{ … }`.
fn skip_item(toks: &[Token<'_>], mut i: usize, limit: usize) -> usize {
    while i < limit {
        match toks[i].text {
            ";" => return i + 1,
            "{" => return (skip_delim(toks, i) + 1).min(limit),
            "(" | "[" => i = skip_delim(toks, i) + 1,
            _ => i += 1,
        }
    }
    limit
}

/// Whether `toks[at]` (`mod`) is immediately preceded by a visibility modifier
/// (`pub` or `pub(…)`).
fn has_leading_pub(toks: &[Token<'_>], at: usize) -> bool {
    if at == 0 {
        return false;
    }
    if toks[at - 1].text == "pub" {
        return true;
    }
    if toks[at - 1].text == ")" {
        let mut depth = 0usize;
        let mut j = at - 1;
        loop {
            match toks[j].text {
                ")" => depth += 1,
                "(" => {
                    depth -= 1;
                    if depth == 0 {
                        return j > 0 && toks[j - 1].text == "pub";
                    }
                }
                _ => {}
            }
            if j == 0 {
                break;
            }
            j -= 1;
        }
    }
    false
}

/// All inline `mod <name> { … }` ranges `(mod_kw_idx, open_brace, close_brace)`.
fn module_ranges(toks: &[Token<'_>], name: &str) -> Vec<(usize, usize, usize)> {
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + 2 < toks.len() {
        if toks[i].text == "mod" && toks[i + 1].text == name && toks[i + 2].text == "{" {
            let open = i + 2;
            let close = skip_delim(toks, open).min(toks.len() - 1);
            ranges.push((i, open, close));
            i = close + 1;
        } else {
            i += 1;
        }
    }
    ranges
}

/// Check that a type token slice names `metered_iter` (with optional `<…>`).
fn is_metered_iter_type(toks: &[Token<'_>], metered_iter: &str) -> bool {
    if toks.is_empty() || toks[0].text != metered_iter {
        return false;
    }
    if toks.len() == 1 {
        return true;
    }
    toks[1].text == "<" && skip_angles(toks, 1) == toks.len() - 1
}

/// Parse an `impl` target type (`Type<…>`, `&Type<…>`, or `&'a Type<…>`).
/// Returns `(type_name, is_ref)`. Rejects `&mut`, paths with `::`, tuples, etc.
fn parse_for_type<'a>(toks: &[Token<'a>]) -> Option<(&'a str, bool)> {
    if toks.is_empty() {
        return None;
    }
    let is_ref = toks[0].text == "&";
    let rest = if is_ref { &toks[1..] } else { toks };
    if rest.is_empty() {
        return None;
    }
    let head = if let Some(lt) = rest.iter().position(|t| t.text == "<") {
        if skip_angles(rest, lt) != rest.len() - 1 {
            return None;
        }
        &rest[..lt]
    } else {
        rest
    };
    if is_ref {
        match head {
            [ty] if is_ident(ty.text) && ty.text != "mut" => Some((ty.text, true)),
            [lt, ty]
                if is_ident(lt.text)
                    && lt.text != "mut"
                    && is_ident(ty.text)
                    && ty.text != "mut" =>
            {
                Some((ty.text, true))
            }
            _ => None,
        }
    } else if head.len() == 1 && is_ident(head[0].text) {
        Some((head[0].text, false))
    } else {
        None
    }
}

/// Parse a trait path before `for` into one of the allowlisted [`TraitSpec`]s.
fn parse_trait_spec(toks: &[Token<'_>]) -> Option<TraitSpec> {
    let mut texts: Vec<&str> = toks.iter().map(|t| t.text).collect();
    if texts.first() == Some(&"::") {
        texts.remove(0);
    }
    match texts.as_slice() {
        ["Default"] | ["std" | "core", "::", "default", "::", "Default"] => {
            Some(TraitSpec::Default)
        }
        ["Iterator"] | ["std" | "core", "::", "iter", "::", "Iterator"] => {
            Some(TraitSpec::Iterator)
        }
        ["IntoIterator"] | ["std" | "core", "::", "iter", "::", "IntoIterator"] => {
            Some(TraitSpec::IntoIterator)
        }
        ["Index", "<", "usize", ">"]
        | ["std" | "core", "::", "ops", "::", "Index", "<", "usize", ">"] => {
            Some(TraitSpec::IndexUsize)
        }
        _ => None,
    }
}

/// Format a short token slice for diagnostic messages.
fn join_tokens(toks: &[Token<'_>]) -> String {
    let mut s = String::new();
    for (idx, t) in toks.iter().enumerate() {
        if idx > 0
            && !matches!(t.text, "::" | "<" | ">" | "," | "(" | ")" | "[" | "]")
            && !matches!(toks[idx - 1].text, "::" | "<" | "&" | "(" | "[")
        {
            s.push(' ');
        }
        s.push_str(t.text);
    }
    s
}

/// Scan a function body for forbidden nested items and non-allowlisted macros.
fn check_fn_body(
    m: &Metered,
    fn_name: &str,
    body: &[Token<'_>],
    out: &mut Vec<(Option<usize>, String)>,
) {
    for (k, tok) in body.iter().enumerate() {
        if FORBIDDEN_IN_FN_BODY.contains(&tok.text) {
            out.push((
                Some(tok.line),
                format!(
                    "disallowed nested `{}` inside `{fn_name}` in `mod {}`",
                    tok.text, m.module
                ),
            ));
            return;
        }
        if is_ident(tok.text)
            && body.get(k + 1).map(|t| t.text) == Some("!")
            && body.get(k + 2).is_some_and(|t| matches!(t.text, "(" | "[" | "{"))
            && tok.text != "vec"
        {
            out.push((
                Some(tok.line),
                format!(
                    "disallowed macro `{}!` inside `{fn_name}` in `mod {}`",
                    tok.text, m.module
                ),
            ));
            return;
        }
    }
}

/// Extract the return type tokens of a `fn` signature (from `->` after the
/// parameter list `(...)` up to `where` or end of signature).
fn fn_return_type<'a>(sig: &'a [Token<'a>]) -> Option<&'a [Token<'a>]> {
    let p_open = sig.iter().position(|t| t.text == "(")?;
    let p_close = skip_delim(sig, p_open);
    let after = sig.get(p_close + 1..)?;
    if after.len() < 2 || after[0].text != "-" || after[1].text != ">" {
        return None;
    }
    let ret = &after[2..];
    let end = ret.iter().position(|t| t.text == "where").unwrap_or(ret.len());
    Some(&ret[..end])
}

/// Check a `struct` definition inside `mod <module>`: must be listed and every
/// field must have no visibility modifier. Returns the index after the struct.
fn check_struct(
    m: &Metered,
    toks: &[Token<'_>],
    kw: usize,
    limit: usize,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    let Some(name_tok) = toks.get(kw + 1) else {
        return limit;
    };
    let struct_name = name_tok.text;
    if !m.types.contains(&struct_name) {
        out.push((
            Some(name_tok.line),
            format!("defines unlisted struct `{struct_name}` in `mod {}`", m.module),
        ));
    }
    // Advance to `{`, `(`, or `;` (skipping `<...>` and `where ...`).
    let mut i = kw + 2;
    while i < limit {
        match toks[i].text {
            "<" => i = skip_angles(toks, i) + 1,
            "{" | "(" | ";" => break,
            _ => i += 1,
        }
    }
    if i >= limit {
        return limit;
    }
    match toks[i].text {
        "{" => {
            let end = skip_delim(toks, i).min(limit);
            let mut j = i + 1;
            while j < end {
                j = skip_attrs(toks, j, end, m.module, out);
                if j >= end {
                    break;
                }
                let (vis_line, after_vis) = parse_visibility(toks, j, end);
                if after_vis >= end {
                    break;
                }
                let field_name = toks[after_vis].text;
                if let Some(line) = vis_line {
                    out.push((
                        Some(line),
                        format!(
                            "field `{field_name}` of `{struct_name}` in `mod {}` must be private (no visibility modifier)",
                            m.module
                        ),
                    ));
                }
                // Advance to next `,` at depth 0 inside `{ ... }`.
                j = after_vis;
                while j < end {
                    match toks[j].text {
                        "," => {
                            j += 1;
                            break;
                        }
                        "<" => j = skip_angles(toks, j) + 1,
                        "(" | "[" | "{" => j = skip_delim(toks, j) + 1,
                        _ => j += 1,
                    }
                }
            }
            end + 1
        }
        "(" => {
            let end = skip_delim(toks, i).min(limit);
            let mut j = i + 1;
            while j < end {
                j = skip_attrs(toks, j, end, m.module, out);
                if j >= end {
                    break;
                }
                let (vis_line, after_vis) = parse_visibility(toks, j, end);
                if let Some(line) = vis_line {
                    out.push((
                        Some(line),
                        format!(
                            "tuple field of `{struct_name}` in `mod {}` must be private (no visibility modifier)",
                            m.module
                        ),
                    ));
                }
                j = after_vis;
                while j < end {
                    match toks[j].text {
                        "," => {
                            j += 1;
                            break;
                        }
                        "<" => j = skip_angles(toks, j) + 1,
                        "(" | "[" | "{" => j = skip_delim(toks, j) + 1,
                        _ => j += 1,
                    }
                }
            }
            find_semi(toks, end + 1, limit) + 1
        }
        _ => i + 1,
    }
}

/// Check an `impl` block inside `mod <module>`. Returns the index after `}`.
fn check_impl(
    m: &Metered,
    toks: &[Token<'_>],
    kw: usize,
    limit: usize,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    let impl_line = toks[kw].line;
    // Find `{` (or `;`) ending the impl header, skipping `<...>`, `(...)`, `[...]`.
    let mut brace = kw + 1;
    while brace < limit {
        match toks[brace].text {
            "{" | ";" => break,
            "<" => brace = skip_angles(toks, brace) + 1,
            "(" | "[" => brace = skip_delim(toks, brace) + 1,
            _ => brace += 1,
        }
    }
    if brace >= limit || toks[brace].text == ";" {
        return (brace + 1).min(limit);
    }
    let body_end = skip_delim(toks, brace).min(limit);

    // Strip optional leading `<...>` generics and trailing `where ...` from header.
    let mut h_start = kw + 1;
    if h_start < brace && toks[h_start].text == "<" {
        h_start = skip_angles(toks, h_start) + 1;
    }
    let mut h_end = h_start;
    let mut for_at = None;
    while h_end < brace {
        match toks[h_end].text {
            "where" => break,
            "for" if for_at.is_none() => {
                for_at = Some(h_end);
                h_end += 1;
            }
            "<" => h_end = skip_angles(toks, h_end) + 1,
            "(" | "[" => h_end = skip_delim(toks, h_end) + 1,
            _ => h_end += 1,
        }
    }

    let matched = if let Some(fa) = for_at {
        let trait_toks = &toks[h_start..fa];
        let type_toks = &toks[fa + 1..h_end];
        let spec = parse_trait_spec(trait_toks);
        let target = parse_for_type(type_toks);
        match (spec, target) {
            (Some(ts), Some((ty, is_ref))) => m.allowed_impls.iter().find(|a| {
                a.trait_spec == ts
                    && a.for_type == ty
                    && if is_ref { a.allow_ref } else { a.allow_val }
            }),
            _ => None,
        }
    } else {
        let type_toks = &toks[h_start..h_end];
        parse_for_type(type_toks).and_then(|(ty, is_ref)| {
            m.allowed_impls.iter().find(|a| {
                a.trait_spec == TraitSpec::Inherent
                    && a.for_type == ty
                    && if is_ref { a.allow_ref } else { a.allow_val }
            })
        })
    };

    let Some(allowed) = matched else {
        let desc = join_tokens(&toks[h_start..h_end]);
        out.push((
            Some(impl_line),
            format!("disallowed `impl {desc}` in `mod {}`: not in the metered allowlist", m.module),
        ));
        return body_end + 1;
    };

    check_impl_body(m, allowed, toks, impl_line, brace, body_end, out);
    body_end + 1
}

/// Check one `fn` inside an allowlisted `impl` block. Returns the index after it.
fn check_impl_fn(
    m: &Metered,
    allowed: &AllowedImpl,
    toks: &[Token<'_>],
    k: usize,
    body_end: usize,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    let Some(fn_tok) = toks.get(k + 1) else {
        return body_end;
    };
    let fn_name = fn_tok.text;
    let fn_line = toks[k].line;
    let mut b = k + 2;
    while b < body_end {
        match toks[b].text {
            "{" | ";" => break,
            "<" => b = skip_angles(toks, b) + 1,
            "(" | "[" => b = skip_delim(toks, b) + 1,
            _ => b += 1,
        }
    }
    let sig = &toks[k + 2..b.min(body_end)];
    if fn_name == "iter"
        && !fn_return_type(sig).is_some_and(|ret| is_metered_iter_type(ret, m.iter_type))
    {
        out.push((
            Some(fn_line),
            format!(
                "`fn iter` on `{}` must return metered iterator `{}`",
                allowed.for_type, m.iter_type
            ),
        ));
    }
    if b < body_end && toks[b].text == "{" {
        let fn_end = skip_delim(toks, b).min(body_end);
        let body = &toks[b + 1..fn_end];
        check_fn_body(m, fn_name, body, out);
        if !allowed.methods.contains(&fn_name) {
            let param_range = sig
                .iter()
                .position(|t| t.text == "(")
                .map_or(&[][..], |p| &sig[p..=skip_delim(sig, p).min(sig.len() - 1)]);
            if let Some(f) =
                param_range.iter().chain(body.iter()).map(|t| t.text).find(|t| m.fields.contains(t))
            {
                out.push((
                    Some(fn_line),
                    format!(
                        "method `{fn_name}` on `{}` names guarded field `{f}`: only allowlisted methods may access guarded fields",
                        allowed.for_type
                    ),
                ));
            }
        }
        fn_end + 1
    } else {
        (b + 1).min(body_end)
    }
}

/// Check the items inside an allowlisted `impl` block body `{ … }`.
fn check_impl_body(
    m: &Metered,
    allowed: &AllowedImpl,
    toks: &[Token<'_>],
    impl_line: usize,
    brace: usize,
    body_end: usize,
    out: &mut Vec<(Option<usize>, String)>,
) {
    let mut saw_into_iter_type = false;
    let mut j = brace + 1;
    while j < body_end {
        if toks[j].text == ";" {
            j += 1;
            continue;
        }
        j = skip_attrs(toks, j, body_end, m.module, out);
        if j >= body_end {
            break;
        }
        let (_, k) = parse_visibility(toks, j, body_end);
        if k >= body_end {
            break;
        }
        match toks[k].text {
            "type" => {
                let semi = find_semi(toks, k + 1, body_end);
                if allowed.trait_spec == TraitSpec::Inherent {
                    out.push((
                        Some(toks[k].line),
                        format!(
                            "disallowed `type` item inside inherent `impl` in `mod {}`",
                            m.module
                        ),
                    ));
                } else if allowed.trait_spec == TraitSpec::IntoIterator
                    && toks.get(k + 1).map(|t| t.text) == Some("IntoIter")
                {
                    saw_into_iter_type = true;
                    let eq = toks[k + 2..semi].iter().position(|t| t.text == "=");
                    let rhs = eq.map_or(&[][..], |e| &toks[k + 3 + e..semi]);
                    if !is_metered_iter_type(rhs, m.iter_type) {
                        out.push((
                            Some(toks[k].line),
                            format!(
                                "`IntoIterator` for `{}` must set `type IntoIter` to `{}` (got `{}`)",
                                allowed.for_type,
                                m.iter_type,
                                join_tokens(rhs)
                            ),
                        ));
                    }
                }
                j = semi + 1;
            }
            "fn" => {
                j = check_impl_fn(m, allowed, toks, k, body_end, out);
            }
            other => {
                out.push((
                    Some(toks[k].line),
                    format!("disallowed item `{other}` inside `impl` in `mod {}`", m.module),
                ));
                j = skip_item(toks, k, body_end);
            }
        }
    }

    if allowed.trait_spec == TraitSpec::IntoIterator && !saw_into_iter_type {
        out.push((
            Some(impl_line),
            format!(
                "`IntoIterator` for `{}` must name metered iterator `{}`",
                allowed.for_type, m.iter_type
            ),
        ));
    }
}

/// Check the body of one `mod <module> { … }` against the module's allowlist.
fn check_module(
    m: &Metered,
    toks: &[Token<'_>],
    open: usize,
    close: usize,
    out: &mut Vec<(Option<usize>, String)>,
) {
    let mut i = open + 1;
    while i < close {
        if toks[i].text == ";" {
            i += 1;
            continue;
        }
        i = skip_attrs(toks, i, close, m.module, out);
        if i >= close {
            break;
        }
        let (vis_line, k) = parse_visibility(toks, i, close);
        if k >= close {
            break;
        }
        match toks[k].text {
            "use" => {
                let semi = find_semi(toks, k + 1, close);
                if let Some(line) = vis_line {
                    out.push((
                        Some(line),
                        format!("disallowed `pub use` re-export inside `mod {}`", m.module),
                    ));
                }
                if let Some(as_tok) = toks[k + 1..semi].iter().find(|t| t.text == "as") {
                    out.push((
                        Some(as_tok.line),
                        format!("disallowed `use … as` alias inside `mod {}`", m.module),
                    ));
                }
                i = semi + 1;
            }
            "type" => {
                let semi = find_semi(toks, k + 1, close);
                out.push((
                    Some(toks[k].line),
                    format!("disallowed `type` alias inside `mod {}`", m.module),
                ));
                i = semi + 1;
            }
            "struct" => {
                i = check_struct(m, toks, k, close, out);
            }
            "impl" => {
                i = check_impl(m, toks, k, close, out);
            }
            "fn" => {
                let Some(fn_tok) = toks.get(k + 1) else {
                    break;
                };
                let fn_name = fn_tok.text;
                let fn_line = toks[k].line;
                let mut b = k + 2;
                while b < close {
                    match toks[b].text {
                        "{" | ";" => break,
                        "<" => b = skip_angles(toks, b) + 1,
                        "(" | "[" => b = skip_delim(toks, b) + 1,
                        _ => b += 1,
                    }
                }
                let sig = &toks[k + 2..b.min(close)];
                if !m.allowed_free_fns.contains(&fn_name) {
                    out.push((
                        Some(fn_line),
                        format!("disallowed free function `{fn_name}` inside `mod {}`", m.module),
                    ));
                } else if fn_name == "metered_iter"
                    && !fn_return_type(sig)
                        .is_some_and(|ret| is_metered_iter_type(ret, m.iter_type))
                {
                    out.push((
                        Some(fn_line),
                        format!("`fn metered_iter` must return metered iterator `{}`", m.iter_type),
                    ));
                }
                if b < close && toks[b].text == "{" {
                    let fn_end = skip_delim(toks, b).min(close);
                    check_fn_body(m, fn_name, &toks[b + 1..fn_end], out);
                    i = fn_end + 1;
                } else {
                    i = (b + 1).min(close);
                }
            }
            other => {
                out.push((
                    Some(toks[k].line),
                    format!("disallowed item `{other}` inside `mod {}`", m.module),
                ));
                i = skip_item(toks, k, close);
            }
        }
    }
}

/// Check tokens outside all `mod <module> { … }` ranges:
/// - no `.field` reads (not followed by `(`);
/// - no `struct <Type>` or `impl … <Type>` for any metered type.
fn check_outside(
    m: &Metered,
    toks: &[Token<'_>],
    ranges: &[(usize, usize, usize)],
    out: &mut Vec<(Option<usize>, String)>,
) {
    let in_mod = |idx: usize| ranges.iter().any(|&(_, open, close)| (open..=close).contains(&idx));
    let mut paren_depth = 0usize;
    let mut i = 0;
    while i < toks.len() {
        if in_mod(i) {
            i += 1;
            continue;
        }
        let t = &toks[i];
        match t.text {
            "(" => paren_depth += 1,
            ")" => paren_depth = paren_depth.saturating_sub(1),
            "." => {
                if let Some(f) = toks.get(i + 1).map(|n| n.text).filter(|f| m.fields.contains(f))
                    && toks.get(i + 2).is_none_or(|n| n.text != "(")
                {
                    out.push((
                        Some(t.line),
                        format!(
                            "reads `.{f}` outside `mod {}`: read the record through its metered view",
                            m.module
                        ),
                    ));
                }
            }
            "struct" => {
                if let Some(ty) = toks.get(i + 1).map(|n| n.text).filter(|ty| m.types.contains(ty))
                {
                    out.push((
                        Some(t.line),
                        format!("defines `struct {ty}` outside `mod {}`", m.module),
                    ));
                }
            }
            "impl" if paren_depth == 0 => {
                let prev = i.checked_sub(1).and_then(|p| toks.get(p)).map(|t| t.text);
                // Ignore return-position `-> impl Trait` and type-position `: impl Trait`.
                if !matches!(prev, Some(":" | ">" | "," | "(")) {
                    let mut brace = i + 1;
                    while brace < toks.len() {
                        match toks[brace].text {
                            "{" | ";" => break,
                            "<" => brace = skip_angles(toks, brace) + 1,
                            "(" | "[" => brace = skip_delim(toks, brace) + 1,
                            _ => brace += 1,
                        }
                    }
                    if brace < toks.len() && toks[brace].text == "{" {
                        let mut h_start = i + 1;
                        if h_start < brace && toks[h_start].text == "<" {
                            h_start = skip_angles(toks, h_start) + 1;
                        }
                        let mut h_end = h_start;
                        let mut for_at = None;
                        while h_end < brace {
                            match toks[h_end].text {
                                "where" => break,
                                "for" if for_at.is_none() => {
                                    for_at = Some(h_end);
                                    h_end += 1;
                                }
                                "<" => h_end = skip_angles(toks, h_end) + 1,
                                "(" | "[" => h_end = skip_delim(toks, h_end) + 1,
                                _ => h_end += 1,
                            }
                        }
                        let target_slice = match for_at {
                            Some(fa) => &toks[fa + 1..h_end],
                            None => &toks[h_start..h_end],
                        };
                        if let Some(ty) =
                            target_slice.iter().map(|t| t.text).find(|ty| m.types.contains(ty))
                        {
                            out.push((
                                Some(t.line),
                                format!("implements for `{ty}` outside `mod {}`", m.module),
                            ));
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// The violations of one metered file's text.
fn check_text(m: &Metered, text: &str) -> Vec<(Option<usize>, String)> {
    let toks = tokens(text);
    let mut out = Vec::new();
    if !toks.iter().any(|t| m.types.contains(&t.text)) {
        return out;
    }
    let ranges = module_ranges(&toks, m.module);
    if ranges.is_empty() {
        out.push((
            None,
            format!("has no `mod {}`, which holds its metered views (WP-235 FR2 FU-3)", m.module),
        ));
        return out;
    }
    for (idx, &(mod_kw, open, close)) in ranges.iter().enumerate() {
        if idx > 0 {
            out.push((
                Some(toks[mod_kw].line),
                format!("duplicate `mod {}`: keep all metered types in one module", m.module),
            ));
        }
        if has_leading_pub(&toks, mod_kw) {
            out.push((
                Some(toks[mod_kw].line),
                format!("`mod {}` must be private (no visibility modifier)", m.module),
            ));
        }
        check_module(m, &toks, open, close, &mut out);
    }
    check_outside(m, &toks, &ranges, &mut out);
    out
}

/// `metered`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for m in METERED {
        if !repo.is_file(m.path) {
            continue;
        }
        let Some(text) = repo.read(m.path) else { continue };
        for (line, message) in check_text(m, &text) {
            out.push(Violation::new(m.path, line, LINT, message));
        }
    }
    out
}
