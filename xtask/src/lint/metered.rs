//! The `metered` lint (`spec/harness.md` §3, WP-235 FR2 FU-3, WP-265): the
//! metered views behind the work counters of the cost guards cannot be
//! bypassed.
//!
//! Each listed file keeps all of its metered types in one private inline module
//! enforced as an **allowlist** (using `rust_tokens`, no second Rust reader):
//! - every listed file must exist (a missing file is a violation);
//! - a file is skipped only when it names NONE of its listed types AND has no
//!   `mod <module>` (so stub files in unrelated fixtures are skipped, while
//!   renaming a type inside `mod <module>` is never skipped);
//! - raw identifiers (`r#ident`) are stripped when matching names everywhere;
//! - the file has exactly one private inline `mod <module> { … }` with no
//!   `#[cfg(…)]` attribute;
//! - every `struct` in the module must be listed, every listed `struct` and
//!   its expected fields must exist, EVERY field of every struct parsed in the
//!   module is automatically guarded (no hand-only field list), and every
//!   field carries no visibility modifier;
//! - only `#[derive(Clone)]` and `#[derive(Copy)]` are allowed (`Debug`,
//!   `PartialEq`, `Eq` are refused);
//! - no `use … as`, `pub use`, standalone `type` aliases, nested `mod`,
//!   `macro_rules!`, unlisted items, or unlisted free functions appear in the
//!   module;
//! - inside function bodies, nested item keywords are refused and only
//!   full-path unshadowable macros (`::std::vec!`, `::core::debug_assert!`,
//!   `::core::debug_assert_eq!`, `::core::debug_assert_ne!`) are allowed;
//! - every `impl` matches an allowlisted `(trait, type)` pair (no `#[cfg]` on
//!   `impl`), every method matches an allowlisted `(name, cfg, signature)` at
//!   most once, every required listed method/free function exists, `Index`
//!   pins `type Output = T`, `Iterator`/`IntoIterator` pin `type Item` and
//!   `type IntoIter` to the metered iterator, and only methods marked
//!   `allow_fields` may name guarded fields;
//! - outside the module, `.field` reads (including `.r#field`), `struct`/
//!   `impl` for any metered type, and unshadowed raw `&PpRecord` parameters
//!   in `inclusions.rs` are refused.

use std::collections::{BTreeSet, HashSet};

use super::Violation;
use super::rust_tokens::{Token, tokens};
use crate::repo::Repo;

const LINT: &str = "metered";

/// Allowed `#[derive(…)]` traits inside a metered module (`O(1)` pointer/value
/// copies only; `Debug`, `PartialEq`, `Eq` walk elements and are refused).
const ALLOWED_DERIVES: &[&str] = &["Clone", "Copy"];

/// Keywords that cannot appear inside function bodies of a metered module.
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
    Debug,
    Default,
    Iterator,
    IntoIterator,
    IndexUsize,
}

/// One expected `struct` and its expected fields inside a metered module.
struct ExpectedStruct {
    name: &'static str,
    fields: &'static [&'static str],
}

/// One allowlisted method (or free function) with pinned `cfg` and signature.
struct AllowedMethod {
    name: &'static str,
    /// Required `#[cfg(…)]` inner tokens (`&[]` means no `#[cfg(…)]` allowed).
    cfg: &'static [&'static str],
    /// Accepted normalized signature strings (at least one must match).
    sigs: &'static [&'static str],
    /// Whether this function may name guarded fields in its params/body.
    allow_fields: bool,
    /// If true, absence does not trigger a dead-entry violation.
    optional: bool,
}

/// One allowlisted `impl` block inside a metered module.
struct AllowedImpl {
    trait_spec: TraitSpec,
    for_type: &'static str,
    allow_ref: bool,
    allow_val: bool,
    methods: &'static [AllowedMethod],
}

/// Guard against holding/reading a raw record type alongside its metered view
/// outside `mod <module>` (WP-265 WA-1: `&PpRecord` in `inclusions.rs`).
struct RawParamGuard {
    raw_type: &'static str,
    view_type: &'static str,
    forward_fn: &'static str,
    forward_target: &'static str,
}

/// One file with metered views.
struct Metered {
    path: &'static str,
    module: &'static str,
    types: &'static [ExpectedStruct],
    iter_type: &'static str,
    allowed_impls: &'static [AllowedImpl],
    allowed_free_fns: &'static [AllowedMethod],
    raw_guard: Option<RawParamGuard>,
}

const fn req_fn(
    name: &'static str,
    sigs: &'static [&'static str],
    allow_fields: bool,
) -> AllowedMethod {
    AllowedMethod { name, cfg: &[], sigs, allow_fields, optional: false }
}

const fn opt_fn(
    name: &'static str,
    sigs: &'static [&'static str],
    allow_fields: bool,
) -> AllowedMethod {
    AllowedMethod { name, cfg: &[], sigs, allow_fields, optional: true }
}

/// The files with metered views and their pinned allowlists.
const METERED: &[Metered] = &[
    Metered {
        path: "crates/slip_digest/src/units.rs",
        module: "chain_list",
        types: &[ExpectedStruct { name: "ChainList", fields: &["items", "visits"] }],
        iter_type: "WorkIter",
        allowed_impls: &[
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "ChainList",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    req_fn("new", &["() -> Self"], true),
                    req_fn("push", &["(&mut self, : DeclId)"], true),
                    req_fn("len", &["(&self) -> usize"], true),
                    req_fn("iter", &["(&self) -> WorkIter<_, DeclId>"], true),
                    req_fn("take_visits", &["(&self) -> u64"], true),
                    req_fn("finish", &["(self) -> SmallDecls"], true),
                ],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IntoIterator,
                for_type: "ChainList",
                allow_ref: true,
                allow_val: false,
                methods: &[opt_fn("into_iter", &["(self) -> Self::IntoIter"], false)],
            },
        ],
        allowed_free_fns: &[],
        raw_guard: None,
    },
    Metered {
        path: "crates/slip_digest/src/walk.rs",
        module: "metered",
        types: &[
            ExpectedStruct { name: "WorkStack", fields: &["buf", "visits"] },
            ExpectedStruct { name: "WorkIter", fields: &["inner", "visits"] },
        ],
        iter_type: "WorkIter",
        allowed_impls: &[
            AllowedImpl {
                trait_spec: TraitSpec::Debug,
                for_type: "WorkStack",
                allow_ref: false,
                allow_val: true,
                methods: &[req_fn(
                    "fmt",
                    &[
                        "(&self, : &mut std::fmt::Formatter<_>) -> std::fmt::Result",
                        "(&self, : &mut core::fmt::Formatter<_>) -> core::fmt::Result",
                        "(&self, : &mut fmt::Formatter<_>) -> fmt::Result",
                    ],
                    false,
                )],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Default,
                for_type: "WorkStack",
                allow_ref: false,
                allow_val: true,
                methods: &[req_fn("default", &["() -> Self"], false)],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "WorkStack",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    req_fn("empty", &["() -> Self"], true),
                    req_fn("with_capacity", &["(: usize) -> Self"], true),
                    req_fn("new", &["(: T) -> Self"], true),
                    req_fn("push", &["(&mut self, : T)"], true),
                    req_fn("pop", &["(&mut self) -> Option<T>"], true),
                    req_fn("extend", &["<I: IntoIterator<Item = T>>(&mut self, : I)"], true),
                    req_fn("clear", &["(&mut self)"], true),
                    req_fn("len", &["(&self) -> usize"], true),
                    AllowedMethod {
                        name: "is_empty",
                        cfg: &["test"],
                        sigs: &["(&self) -> bool"],
                        allow_fields: true,
                        optional: false,
                    },
                    req_fn("capacity", &["(&self) -> usize"], true),
                    req_fn("iter", &["(&self) -> WorkIter<_, T>"], true),
                    req_fn("take_visits", &["(&self) -> u64"], true),
                    req_fn("into_vec", &["(self) -> Vec<T>"], true),
                ],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Iterator,
                for_type: "WorkIter",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    req_fn(
                        "next",
                        &["(&mut self) -> Option<Self::Item>", "(&mut self) -> Option<&a T>"],
                        true,
                    ),
                    opt_fn("size_hint", &["(&self) -> (usize, Option<usize>)"], true),
                ],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IntoIterator,
                for_type: "WorkStack",
                allow_ref: true,
                allow_val: false,
                methods: &[req_fn("into_iter", &["(self) -> Self::IntoIter"], false)],
            },
        ],
        allowed_free_fns: &[req_fn(
            "metered_iter",
            &["<a, T>(: &a [T], : &a std::cell::Cell<u64>) -> WorkIter<a, T>"],
            true,
        )],
        raw_guard: None,
    },
    Metered {
        path: "crates/slip_kiln/src/inclusions.rs",
        module: "metered",
        types: &[
            ExpectedStruct { name: "MeteredSlice", fields: &["slice", "steps"] },
            ExpectedStruct { name: "MeteredIter", fields: &["inner", "steps"] },
            ExpectedStruct { name: "MeteredRecord", fields: &["inner", "steps"] },
        ],
        iter_type: "MeteredIter",
        allowed_impls: &[
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "MeteredSlice",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    req_fn("bump", &["(&self, : u64)"], true),
                    req_fn("len", &["(&self) -> usize"], true),
                    req_fn("is_empty", &["(&self) -> bool"], true),
                    req_fn("get", &["(&self, : usize) -> Option<&a T>"], true),
                    req_fn("iter", &["(&self) -> MeteredIter<a, T>"], true),
                ],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IndexUsize,
                for_type: "MeteredSlice",
                allow_ref: false,
                allow_val: true,
                methods: &[req_fn(
                    "index",
                    &["(&self, : usize) -> &Self::Output", "(&self, : usize) -> &T"],
                    true,
                )],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Iterator,
                for_type: "MeteredIter",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    req_fn(
                        "next",
                        &["(&mut self) -> Option<Self::Item>", "(&mut self) -> Option<&a T>"],
                        true,
                    ),
                    opt_fn("size_hint", &["(&self) -> (usize, Option<usize>)"], true),
                ],
            },
            AllowedImpl {
                trait_spec: TraitSpec::IntoIterator,
                for_type: "MeteredSlice",
                allow_ref: true,
                allow_val: true,
                methods: &[req_fn("into_iter", &["(self) -> Self::IntoIter"], false)],
            },
            AllowedImpl {
                trait_spec: TraitSpec::Inherent,
                for_type: "MeteredRecord",
                allow_ref: false,
                allow_val: true,
                methods: &[
                    req_fn("new", &["(: &a PpRecord, : &a Cell<u64>) -> Self"], true),
                    req_fn("bump", &["(&self, : u64)"], true),
                    req_fn("slice", &["<T>(&self, : &a [T]) -> MeteredSlice<a, T>"], true),
                    req_fn("gaps", &["(&self) -> RecordFlags"], true),
                    req_fn("scope", &["(&self) -> PpRecordScope"], true),
                    req_fn("incs", &["(&self) -> MeteredSlice<a, Inclusion>"], true),
                    req_fn("conds", &["(&self) -> MeteredSlice<a, Conditional>"], true),
                    req_fn("defs", &["(&self) -> MeteredSlice<a, Definition>"], true),
                    req_fn("undefs", &["(&self) -> MeteredSlice<a, Undef>"], true),
                    req_fn("stack_events", &["(&self) -> MeteredSlice<a, StackEvent>"], true),
                    req_fn("onces", &["(&self) -> MeteredSlice<a, Loc>"], true),
                    req_fn("images", &["(&self) -> MeteredSlice<a, ImageUnit>"], true),
                    req_fn(
                        "skipped_inclusions",
                        &["(&self) -> MeteredSlice<a, SkippedInclusion>"],
                        true,
                    ),
                    req_fn(
                        "reads",
                        &["(&self, : impl Into<ReadOwner>) -> MeteredSlice<a, Read>"],
                        true,
                    ),
                    req_fn("def", &["(&self, : DefIx) -> &a Definition"], true),
                    req_fn("cond", &["(&self, : CondIx) -> &a Conditional"], true),
                    req_fn(
                        "inclusion_of",
                        &["(&self, : &SourceManager, : Loc) -> IncContext"],
                        true,
                    ),
                    req_fn("enclosing", &["(&self, : CondIx) -> Option<CondIx>"], true),
                ],
            },
        ],
        allowed_free_fns: &[],
        raw_guard: Some(RawParamGuard {
            raw_type: "PpRecord",
            view_type: "MeteredRecord",
            forward_fn: "from_record",
            forward_target: "from_record_counted",
        }),
    },
];

fn is_ident(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b == b'_' || b.is_ascii_alphabetic() || b >= 0x80)
}

/// Collapse `r # <ident>` raw-identifier triples into `<ident>` (WP-265 N-5).
fn strip_raw_idents<'a>(raw: &[Token<'a>]) -> Vec<Token<'a>> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i].text == "r"
            && raw.get(i + 1).is_some_and(|t| t.text == "#")
            && raw.get(i + 2).is_some_and(|t| is_ident(t.text))
        {
            out.push(Token { text: raw[i + 2].text, line: raw[i].line });
            i += 3;
        } else {
            out.push(raw[i].clone());
            i += 1;
        }
    }
    out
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

/// Index of the `>` matching `toks[open]` (`<`), treating `->` as an arrow.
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

/// Parsed attributes attached to one item inside a metered module.
struct ParsedAttrs<'a> {
    /// Each `#[cfg(…)]` attribute's inner token texts and line.
    cfgs: Vec<(usize, Vec<&'a str>)>,
}

/// Context of an attribute list (controls which attribute names are allowed).
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttrCtx {
    Struct,
    Impl,
    Fn,
    Field,
}

/// Advance past `#[…]` / `#![…]` attributes starting at `i`, enforcing
/// allowlisted derives and `#[cfg(…)]` placement.
fn parse_attrs<'a>(
    toks: &[Token<'a>],
    mut i: usize,
    limit: usize,
    module: &str,
    ctx: AttrCtx,
    out: &mut Vec<(Option<usize>, String)>,
) -> (usize, ParsedAttrs<'a>) {
    let mut cfgs = Vec::new();
    while i < limit && toks[i].text == "#" {
        let bracket = if toks.get(i + 1).map(|t| t.text) == Some("!") { i + 2 } else { i + 1 };
        if toks.get(bracket).map(|t| t.text) != Some("[") {
            break;
        }
        let end = skip_delim(toks, bracket).min(limit);
        let attr_line = toks[i].line;
        let attr_name = toks.get(bracket + 1).map_or("", |t| t.text);
        match attr_name {
            "derive" if toks.get(bracket + 2).map(|t| t.text) == Some("(") => {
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
            "cfg" if toks.get(bracket + 2).map(|t| t.text) == Some("(") => {
                let p_open = bracket + 2;
                let p_close = skip_delim(toks, p_open).min(end);
                let inner: Vec<&'a str> =
                    toks[p_open + 1..p_close].iter().map(|t| t.text).collect();
                if ctx == AttrCtx::Fn {
                    cfgs.push((attr_line, inner));
                } else {
                    out.push((
                        Some(attr_line),
                        format!("disallowed `#[cfg(…)]` on non-fn item inside `mod {module}`"),
                    ));
                }
            }
            "cfg_attr" if toks.get(bracket + 2).map(|t| t.text) == Some("(") => {
                let p_open = bracket + 2;
                let p_close = skip_delim(toks, p_open).min(end);
                // Allow only `#[cfg_attr(<cond>, expect(…)|allow(…))]` on `fn`.
                let mut comma = None;
                let mut j = p_open + 1;
                while j < p_close {
                    match toks[j].text {
                        "," => {
                            comma = Some(j);
                            break;
                        }
                        "(" | "[" | "{" => j = skip_delim(toks, j) + 1,
                        _ => j += 1,
                    }
                }
                let inner_name = comma.and_then(|c| toks.get(c + 1)).map(|t| t.text);
                if ctx != AttrCtx::Fn || !matches!(inner_name, Some("expect" | "allow")) {
                    out.push((
                        Some(attr_line),
                        format!("disallowed `#[cfg_attr(…)]` inside `mod {module}`"),
                    ));
                }
            }
            "inline" | "allow" | "expect" | "doc" => {}
            other => {
                out.push((
                    Some(attr_line),
                    format!("disallowed attribute `#[{other}]` inside `mod {module}`"),
                ));
            }
        }
        i = end + 1;
    }
    (i, ParsedAttrs { cfgs })
}

/// If `toks[i]` is `pub` (with optional `(…)`), returns `(Some(line), next)`.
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

/// Whether `toks[at]` (`mod`) is immediately preceded by `pub` or `pub(…)`,
/// and whether a `#[cfg(…)]` attribute sits directly before it.
fn leading_mod_modifiers(toks: &[Token<'_>], at: usize) -> (bool, bool) {
    let mut j = at;
    let mut has_pub = false;
    if j > 0 && toks[j - 1].text == "pub" {
        has_pub = true;
        j -= 1;
    } else if j > 0 && toks[j - 1].text == ")" {
        let mut depth = 0usize;
        let mut k = j - 1;
        loop {
            match toks[k].text {
                ")" => depth += 1,
                "(" => {
                    depth -= 1;
                    if depth == 0 {
                        if k > 0 && toks[k - 1].text == "pub" {
                            has_pub = true;
                            j = k - 1;
                        }
                        break;
                    }
                }
                _ => {}
            }
            if k == 0 {
                break;
            }
            k -= 1;
        }
    }
    let mut has_cfg = false;
    while j > 0 && toks[j - 1].text == "]" {
        let mut depth = 0usize;
        let mut k = j - 1;
        let mut open = None;
        loop {
            match toks[k].text {
                "]" => depth += 1,
                "[" => {
                    depth -= 1;
                    if depth == 0 {
                        open = Some(k);
                        break;
                    }
                }
                _ => {}
            }
            if k == 0 {
                break;
            }
            k -= 1;
        }
        let Some(o) = open else { break };
        if o > 0 && toks[o - 1].text == "#" {
            if toks.get(o + 1).is_some_and(|t| matches!(t.text, "cfg" | "cfg_attr")) {
                has_cfg = true;
            }
            j = o - 1;
        } else {
            break;
        }
    }
    (has_pub, has_cfg)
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

fn is_metered_iter_type(toks: &[Token<'_>], iter_type: &str) -> bool {
    if toks.is_empty() || toks[0].text != iter_type {
        return false;
    }
    if toks.len() == 1 {
        return true;
    }
    toks[1].text == "<" && skip_angles(toks, 1) == toks.len() - 1
}

/// Whether `toks` is `&T` or `&'a T` (for `Iterator::Item` / `IntoIterator::Item`).
fn is_elem_ref_item(toks: &[Token<'_>]) -> bool {
    match toks.iter().map(|t| t.text).collect::<Vec<_>>().as_slice() {
        ["&", "T"] => true,
        ["&", lt, "T"] if is_ident(lt) && *lt != "mut" => true,
        _ => false,
    }
}

/// Parse an `impl` target type (`Type<…>`, `&Type<…>`, or `&'a Type<…>`).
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
        ["Debug"] | ["fmt", "::", "Debug"] | ["std" | "core", "::", "fmt", "::", "Debug"] => {
            Some(TraitSpec::Debug)
        }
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

/// Deterministic formatting of a token slice for pinned signature comparison
/// and diagnostics.
fn join_texts(texts: &[&str]) -> String {
    let mut s = String::new();
    for (idx, &text) in texts.iter().enumerate() {
        let prev = if idx > 0 { texts[idx - 1] } else { "" };
        let prev2 = if idx > 1 { texts[idx - 2] } else { "" };
        let no_space = idx == 0
            || matches!(text, "::" | "<" | ">" | "," | ")" | "]" | ";")
            || (text == ":" && !matches!(prev, "," | "("))
            || (text == "(" && (is_ident(prev) || (prev == ">" && prev2 != "-")))
            || matches!(prev, "::" | "<" | "&" | "(" | "[")
            || (prev == "-" && text == ">");
        if !no_space {
            s.push(' ');
        }
        s.push_str(text);
    }
    s
}

fn join_tokens(toks: &[Token<'_>]) -> String {
    let texts: Vec<&str> = toks.iter().map(|t| t.text).collect();
    join_texts(&texts)
}

/// Normalize a `fn` signature (from optional `<…>` through `(…)` and optional
/// `-> …` / `where …`) by stripping simple local parameter names (`name: T` ->
/// `: T`), while preserving `self` receivers and any destructuring patterns.
fn normalize_fn_sig(sig: &[Token<'_>]) -> String {
    let mut out: Vec<&str> = Vec::with_capacity(sig.len());
    let Some(p_open) = sig.iter().position(|t| t.text == "(") else {
        return join_tokens(sig);
    };
    let p_close = skip_delim(sig, p_open).min(sig.len().saturating_sub(1));
    for t in &sig[..=p_open] {
        out.push(t.text);
    }
    // Split params inside `(...)` at depth 0 on `,`.
    let mut start = p_open + 1;
    let mut first_param = true;
    while start < p_close {
        let mut end = start;
        let mut colon = None;
        while end < p_close {
            match sig[end].text {
                "," => break,
                ":" if colon.is_none() => {
                    colon = Some(end);
                    end += 1;
                }
                "<" => end = skip_angles(sig, end) + 1,
                "(" | "[" | "{" => end = skip_delim(sig, end) + 1,
                _ => end += 1,
            }
        }
        let param = &sig[start..end.min(p_close)];
        if !param.is_empty() {
            if !first_param {
                out.push(",");
            }
            first_param = false;
            if let Some(c) = colon {
                let pat = &sig[start..c];
                let simple = matches!(pat, [a] if is_ident(a.text))
                    || matches!(pat, [m, a] if m.text == "mut" && is_ident(a.text));
                if simple {
                    for t in &sig[c..end.min(p_close)] {
                        out.push(t.text);
                    }
                } else {
                    for t in param {
                        out.push(t.text);
                    }
                }
            } else {
                for t in param {
                    out.push(t.text);
                }
            }
        }
        start = end + 1;
    }
    for t in &sig[p_close..] {
        out.push(t.text);
    }
    join_texts(&out)
}

/// Whether `body[k]` (an ident followed by `!` and `(`, `[`, or `{`) is an
/// unshadowable full-path std/core macro (`::std::vec!`, `::core::debug_assert*!`).
fn is_allowed_full_path_macro(body: &[Token<'_>], k: usize) -> bool {
    if k < 3 || body[k - 3].text != "::" || body[k - 1].text != "::" {
        return false;
    }
    matches!(
        (body[k - 2].text, body[k].text),
        ("std", "vec") | ("core", "debug_assert" | "debug_assert_eq" | "debug_assert_ne")
    )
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
            && !is_allowed_full_path_macro(body, k)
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

/// Check that a `fn`'s `#[cfg(…)]` attributes match `allowed.cfg`.
fn check_fn_cfg(
    m: &Metered,
    target: &str,
    allowed: &AllowedMethod,
    attrs: &ParsedAttrs<'_>,
    fn_line: usize,
    out: &mut Vec<(Option<usize>, String)>,
) {
    if allowed.cfg.is_empty() {
        for (line, inner) in &attrs.cfgs {
            out.push((
                Some(*line),
                format!(
                    "disallowed `#[cfg({})]` on `{target}::{}` in `mod {}`",
                    join_texts(inner),
                    allowed.name,
                    m.module
                ),
            ));
        }
    } else if attrs.cfgs.len() != 1 || attrs.cfgs[0].1.as_slice() != allowed.cfg {
        out.push((
            Some(fn_line),
            format!(
                "`{target}::{}` in `mod {}` must carry exactly `#[cfg({})]`",
                allowed.name,
                m.module,
                join_texts(allowed.cfg)
            ),
        ));
    }
}

/// First pass over `mod <module>`: collect every struct name and every field
/// name parsed from struct definitions (so EVERY field of every struct in the
/// module is automatically guarded; WP-265 SF-3).
fn collect_struct_fields<'a>(
    toks: &[Token<'a>],
    open: usize,
    close: usize,
) -> (BTreeSet<&'a str>, Vec<(&'a str, BTreeSet<&'a str>)>) {
    let mut all_fields = BTreeSet::new();
    let mut per_struct = Vec::new();
    let mut i = open + 1;
    while i < close {
        if toks[i].text == "#" && toks.get(i + 1).map(|t| t.text) == Some("[") {
            i = skip_delim(toks, i + 1).min(close) + 1;
            continue;
        }
        let (_, k) = parse_visibility(toks, i, close);
        if k >= close {
            break;
        }
        if toks[k].text == "struct"
            && let Some(name_tok) = toks.get(k + 1)
        {
            let mut j = k + 2;
            while j < close {
                match toks[j].text {
                    "<" => j = skip_angles(toks, j) + 1,
                    "{" | "(" | ";" => break,
                    _ => j += 1,
                }
            }
            let mut fields = BTreeSet::new();
            if j < close && toks[j].text == "{" {
                let end = skip_delim(toks, j).min(close);
                let mut f = j + 1;
                while f < end {
                    while f < end
                        && toks[f].text == "#"
                        && toks.get(f + 1).map(|t| t.text) == Some("[")
                    {
                        f = skip_delim(toks, f + 1).min(end) + 1;
                    }
                    let (_, after_vis) = parse_visibility(toks, f, end);
                    if after_vis >= end {
                        break;
                    }
                    if is_ident(toks[after_vis].text) {
                        fields.insert(toks[after_vis].text);
                        all_fields.insert(toks[after_vis].text);
                    }
                    f = after_vis;
                    while f < end {
                        match toks[f].text {
                            "," => {
                                f += 1;
                                break;
                            }
                            "<" => f = skip_angles(toks, f) + 1,
                            "(" | "[" | "{" => f = skip_delim(toks, f) + 1,
                            _ => f += 1,
                        }
                    }
                }
                i = end + 1;
            } else {
                i = skip_item(toks, k, close);
            }
            per_struct.push((name_tok.text, fields));
        } else {
            i = skip_item(toks, k, close);
        }
    }
    (all_fields, per_struct)
}

/// Check one `struct` definition inside `mod <module>`: must be listed and
/// every field must have no visibility modifier.
fn check_struct<'a>(
    m: &Metered,
    toks: &[Token<'a>],
    kw: usize,
    limit: usize,
    seen_structs: &mut HashSet<&'a str>,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    let Some(name_tok) = toks.get(kw + 1) else {
        return limit;
    };
    let struct_name = name_tok.text;
    if !m.types.iter().any(|t| t.name == struct_name) {
        out.push((
            Some(name_tok.line),
            format!("defines unlisted struct `{struct_name}` in `mod {}`", m.module),
        ));
    } else if !seen_structs.insert(struct_name) {
        out.push((
            Some(name_tok.line),
            format!("duplicate struct `{struct_name}` in `mod {}`", m.module),
        ));
    }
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
                (j, _) = parse_attrs(toks, j, end, m.module, AttrCtx::Field, out);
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
                (j, _) = parse_attrs(toks, j, end, m.module, AttrCtx::Field, out);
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

/// Mutable tracking state across a single `mod <module>` check.
struct ModState<'a> {
    guarded_fields: BTreeSet<&'a str>,
    seen_structs: HashSet<&'a str>,
    seen_methods: HashSet<(usize, &'a str)>,
    seen_free_fns: HashSet<&'a str>,
}

/// Check one `fn` inside an allowlisted `impl` block.
#[allow(clippy::too_many_arguments)]
fn check_impl_fn<'a>(
    m: &Metered,
    impl_idx: usize,
    allowed: &AllowedImpl,
    attrs: &ParsedAttrs<'a>,
    toks: &[Token<'a>],
    k: usize,
    body_end: usize,
    state: &mut ModState<'a>,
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
    let norm_sig = normalize_fn_sig(sig);
    let spec = allowed.methods.iter().find(|am| am.name == fn_name);
    if b < body_end && toks[b].text == "{" {
        let fn_end = skip_delim(toks, b).min(body_end);
        let body = &toks[b + 1..fn_end];
        check_fn_body(m, fn_name, body, out);
        match spec {
            None => {
                out.push((
                    Some(fn_line),
                    format!(
                        "disallowed method `{fn_name}` on `{}` in `mod {}`: not in the metered allowlist",
                        allowed.for_type, m.module
                    ),
                ));
            }
            Some(am) => {
                if !state.seen_methods.insert((impl_idx, fn_name)) {
                    // `IntoIterator` on `MeteredSlice` has two impls (value and `&`),
                    // both legally defining `into_iter` once each; track per-impl for
                    // `IntoIterator` with both `allow_val && allow_ref` separately.
                    if !(allowed.trait_spec == TraitSpec::IntoIterator
                        && allowed.allow_ref
                        && allowed.allow_val)
                    {
                        out.push((
                            Some(fn_line),
                            format!(
                                "duplicate method `{fn_name}` on `{}` in `mod {}`",
                                allowed.for_type, m.module
                            ),
                        ));
                    }
                }
                check_fn_cfg(m, allowed.for_type, am, attrs, fn_line, out);
                if !am.sigs.contains(&norm_sig.as_str()) {
                    out.push((
                        Some(fn_line),
                        format!(
                            "signature mismatch for `{}::{fn_name}` in `mod {}`: got `{norm_sig}`, expected `{}`",
                            allowed.for_type, m.module, am.sigs[0]
                        ),
                    ));
                }
                if !am.allow_fields {
                    let param_range = sig
                        .iter()
                        .position(|t| t.text == "(")
                        .map_or(&[][..], |p| &sig[p..=skip_delim(sig, p).min(sig.len() - 1)]);
                    if let Some(f) = param_range
                        .iter()
                        .chain(body.iter())
                        .map(|t| t.text)
                        .find(|t| state.guarded_fields.contains(t))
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
            }
        }
        fn_end + 1
    } else {
        (b + 1).min(body_end)
    }
}

/// Check an associated `type` item inside an allowlisted `impl` block.
#[allow(clippy::too_many_arguments)]
fn check_impl_assoc_type(
    m: &Metered,
    allowed: &AllowedImpl,
    toks: &[Token<'_>],
    k: usize,
    semi: usize,
    saw_into_iter: &mut bool,
    saw_output: &mut bool,
    saw_item: &mut bool,
    out: &mut Vec<(Option<usize>, String)>,
) {
    let assoc = toks.get(k + 1).map_or("", |t| t.text);
    let eq = toks[k + 2..semi].iter().position(|t| t.text == "=");
    let rhs = eq.map_or(&[][..], |e| &toks[k + 3 + e..semi]);
    match (allowed.trait_spec, assoc) {
        (TraitSpec::IntoIterator, "IntoIter") => {
            *saw_into_iter = true;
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
        (TraitSpec::IntoIterator | TraitSpec::Iterator, "Item") => {
            *saw_item = true;
            if !is_elem_ref_item(rhs) {
                out.push((
                    Some(toks[k].line),
                    format!(
                        "`type Item` for `{}` must be `&'a T` (got `{}`)",
                        allowed.for_type,
                        join_tokens(rhs)
                    ),
                ));
            }
        }
        (TraitSpec::IndexUsize, "Output") => {
            *saw_output = true;
            if rhs.len() != 1 || rhs[0].text != "T" {
                out.push((
                    Some(toks[k].line),
                    format!(
                        "`Index<usize>` for `{}` must set `type Output = T` (got `{}`)",
                        allowed.for_type,
                        join_tokens(rhs)
                    ),
                ));
            }
        }
        _ => {
            out.push((
                Some(toks[k].line),
                format!("disallowed `type {assoc}` item inside `impl` in `mod {}`", m.module),
            ));
        }
    }
}

/// Check the items inside an allowlisted `impl` block body `{ … }`.
#[allow(clippy::too_many_arguments)]
fn check_impl_body<'a>(
    m: &Metered,
    impl_idx: usize,
    allowed: &AllowedImpl,
    toks: &[Token<'a>],
    impl_line: usize,
    brace: usize,
    body_end: usize,
    state: &mut ModState<'a>,
    out: &mut Vec<(Option<usize>, String)>,
) {
    let mut saw_into_iter = false;
    let mut saw_output = false;
    let mut saw_item = false;
    let mut local_fns: HashSet<&'a str> = HashSet::new();
    let mut j = brace + 1;
    while j < body_end {
        if toks[j].text == ";" {
            j += 1;
            continue;
        }
        let attrs;
        (j, attrs) = parse_attrs(toks, j, body_end, m.module, AttrCtx::Fn, out);
        if j >= body_end {
            break;
        }
        let (_, mut k) = parse_visibility(toks, j, body_end);
        if k >= body_end {
            break;
        }
        // Allow `const fn` (WP-265 N-4), while still rejecting `const X: ...`.
        if toks[k].text == "const" && toks.get(k + 1).map(|t| t.text) == Some("fn") {
            k += 1;
        }
        match toks[k].text {
            "type" => {
                let semi = find_semi(toks, k + 1, body_end);
                check_impl_assoc_type(
                    m,
                    allowed,
                    toks,
                    k,
                    semi,
                    &mut saw_into_iter,
                    &mut saw_output,
                    &mut saw_item,
                    out,
                );
                j = semi + 1;
            }
            "fn" => {
                if let Some(name) = toks.get(k + 1).map(|t| t.text)
                    && !local_fns.insert(name)
                {
                    out.push((
                        Some(toks[k].line),
                        format!(
                            "duplicate method `{name}` in `impl` for `{}` in `mod {}`",
                            allowed.for_type, m.module
                        ),
                    ));
                }
                j = check_impl_fn(m, impl_idx, allowed, &attrs, toks, k, body_end, state, out);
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

    if allowed.trait_spec == TraitSpec::IntoIterator && !saw_into_iter {
        out.push((
            Some(impl_line),
            format!(
                "`IntoIterator` for `{}` must name metered iterator `{}`",
                allowed.for_type, m.iter_type
            ),
        ));
    }
    if allowed.trait_spec == TraitSpec::IndexUsize && !saw_output {
        out.push((
            Some(impl_line),
            format!("`Index<usize>` for `{}` must set `type Output = T`", allowed.for_type),
        ));
    }
    if matches!(allowed.trait_spec, TraitSpec::Iterator | TraitSpec::IntoIterator) && !saw_item {
        out.push((
            Some(impl_line),
            format!("`impl` for `{}` must set `type Item = &'a T`", allowed.for_type),
        ));
    }
}

/// Check an `impl` block inside `mod <module>`.
fn check_impl<'a>(
    m: &Metered,
    toks: &[Token<'a>],
    kw: usize,
    limit: usize,
    state: &mut ModState<'a>,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    let impl_line = toks[kw].line;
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
        match (parse_trait_spec(trait_toks), parse_for_type(type_toks)) {
            (Some(ts), Some((ty, is_ref))) => m.allowed_impls.iter().enumerate().find(|(_, a)| {
                a.trait_spec == ts
                    && a.for_type == ty
                    && if is_ref { a.allow_ref } else { a.allow_val }
            }),
            _ => None,
        }
    } else {
        parse_for_type(&toks[h_start..h_end]).and_then(|(ty, is_ref)| {
            m.allowed_impls.iter().enumerate().find(|(_, a)| {
                a.trait_spec == TraitSpec::Inherent
                    && a.for_type == ty
                    && if is_ref { a.allow_ref } else { a.allow_val }
            })
        })
    };

    let Some((impl_idx, allowed)) = matched else {
        let desc = join_tokens(&toks[h_start..h_end]);
        out.push((
            Some(impl_line),
            format!("disallowed `impl {desc}` in `mod {}`: not in the metered allowlist", m.module),
        ));
        return body_end + 1;
    };

    check_impl_body(m, impl_idx, allowed, toks, impl_line, brace, body_end, state, out);
    body_end + 1
}

/// Check a free `fn` at top level of `mod <module>`.
fn check_free_fn<'a>(
    m: &Metered,
    attrs: &ParsedAttrs<'a>,
    toks: &[Token<'a>],
    k: usize,
    close: usize,
    state: &mut ModState<'a>,
    out: &mut Vec<(Option<usize>, String)>,
) -> usize {
    let Some(fn_tok) = toks.get(k + 1) else {
        return close;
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
    let norm_sig = normalize_fn_sig(sig);
    match m.allowed_free_fns.iter().find(|f| f.name == fn_name) {
        None => {
            out.push((
                Some(fn_line),
                format!("disallowed free function `{fn_name}` inside `mod {}`", m.module),
            ));
        }
        Some(am) => {
            if !state.seen_free_fns.insert(fn_name) {
                out.push((
                    Some(fn_line),
                    format!("duplicate free function `{fn_name}` inside `mod {}`", m.module),
                ));
            }
            check_fn_cfg(m, m.module, am, attrs, fn_line, out);
            if !am.sigs.contains(&norm_sig.as_str()) {
                out.push((
                    Some(fn_line),
                    format!(
                        "signature mismatch for free function `{fn_name}` in `mod {}`: got `{norm_sig}`, expected `{}`",
                        m.module, am.sigs[0]
                    ),
                ));
            }
        }
    }
    if b < close && toks[b].text == "{" {
        let fn_end = skip_delim(toks, b).min(close);
        check_fn_body(m, fn_name, &toks[b + 1..fn_end], out);
        fn_end + 1
    } else {
        (b + 1).min(close)
    }
}

/// Peek at the item keyword after attributes and optional visibility so we
/// choose the right [`AttrCtx`].
fn peek_item_ctx(toks: &[Token<'_>], mut i: usize, close: usize) -> AttrCtx {
    while i < close && toks[i].text == "#" {
        let b = if toks.get(i + 1).map(|t| t.text) == Some("!") { i + 2 } else { i + 1 };
        if toks.get(b).map(|t| t.text) != Some("[") {
            break;
        }
        i = skip_delim(toks, b).min(close) + 1;
    }
    let (_, k) = parse_visibility(toks, i, close);
    match toks.get(k).map(|t| t.text) {
        Some("struct") => AttrCtx::Struct,
        Some("fn") => AttrCtx::Fn,
        Some("const") if toks.get(k + 1).map(|t| t.text) == Some("fn") => AttrCtx::Fn,
        _ => AttrCtx::Impl,
    }
}

/// Check the body of one `mod <module> { … }` against the module's allowlist,
/// returning all dynamically parsed guarded field names.
fn check_module<'a>(
    m: &Metered,
    toks: &[Token<'a>],
    mod_line: usize,
    open: usize,
    close: usize,
    out: &mut Vec<(Option<usize>, String)>,
) -> BTreeSet<&'a str> {
    let (guarded_fields, per_struct) = collect_struct_fields(toks, open, close);
    let mut state = ModState {
        guarded_fields,
        seen_structs: HashSet::new(),
        seen_methods: HashSet::new(),
        seen_free_fns: HashSet::new(),
    };

    let mut i = open + 1;
    while i < close {
        if toks[i].text == ";" {
            i += 1;
            continue;
        }
        let ctx = peek_item_ctx(toks, i, close);
        let attrs;
        (i, attrs) = parse_attrs(toks, i, close, m.module, ctx, out);
        if i >= close {
            break;
        }
        let (vis_line, mut k) = parse_visibility(toks, i, close);
        if k >= close {
            break;
        }
        if toks[k].text == "const" && toks.get(k + 1).map(|t| t.text) == Some("fn") {
            k += 1;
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
                i = check_struct(m, toks, k, close, &mut state.seen_structs, out);
            }
            "impl" => {
                i = check_impl(m, toks, k, close, &mut state, out);
            }
            "fn" => {
                i = check_free_fn(m, &attrs, toks, k, close, &mut state, out);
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

    check_dead_entries(m, mod_line, &per_struct, &state, out);
    state.guarded_fields
}

/// Dead-entry checks (WP-265 SF-3): every listed type, expected field, and
/// required method / free function must still exist in the module.
fn check_dead_entries(
    m: &Metered,
    mod_line: usize,
    per_struct: &[(&str, BTreeSet<&str>)],
    state: &ModState<'_>,
    out: &mut Vec<(Option<usize>, String)>,
) {
    for expected in m.types {
        if !state.seen_structs.contains(expected.name) {
            out.push((
                Some(mod_line),
                format!("missing listed struct `{}` in `mod {}`", expected.name, m.module),
            ));
        } else if let Some((_, parsed_fields)) =
            per_struct.iter().find(|(n, _)| *n == expected.name)
        {
            for &f in expected.fields {
                if !parsed_fields.contains(f) {
                    out.push((
                        Some(mod_line),
                        format!(
                            "missing listed field `{f}` on `{}` in `mod {}`",
                            expected.name, m.module
                        ),
                    ));
                }
            }
        }
    }
    for (idx, imp) in m.allowed_impls.iter().enumerate() {
        for am in imp.methods {
            if !am.optional && !state.seen_methods.contains(&(idx, am.name)) {
                out.push((
                    Some(mod_line),
                    format!(
                        "missing listed method `{}::{}` in `mod {}`",
                        imp.for_type, am.name, m.module
                    ),
                ));
            }
        }
    }
    for f in m.allowed_free_fns {
        if !f.optional && !state.seen_free_fns.contains(f.name) {
            out.push((
                Some(mod_line),
                format!("missing listed free function `{}` in `mod {}`", f.name, m.module),
            ));
        }
    }
}

/// Check a function outside `mod <module>` that takes a parameter mentioning
/// `guard.raw_type` (e.g. `&PpRecord` in `inclusions.rs`, WP-265 WA-1).
fn check_raw_param_fn(
    m: &Metered,
    guard: &RawParamGuard,
    toks: &[Token<'_>],
    fn_kw: usize,
    out: &mut Vec<(Option<usize>, String)>,
) {
    let Some(fn_tok) = toks.get(fn_kw + 1) else { return };
    let fn_name = fn_tok.text;
    let mut p_open = fn_kw + 2;
    while p_open < toks.len() && toks[p_open].text != "(" {
        match toks[p_open].text {
            "<" => p_open = skip_angles(toks, p_open) + 1,
            "{" | ";" => return,
            _ => p_open += 1,
        }
    }
    if p_open >= toks.len() {
        return;
    }
    let p_close = skip_delim(toks, p_open);
    // Find opening `{` of fn body.
    let mut b_open = p_close + 1;
    while b_open < toks.len() && toks[b_open].text != "{" {
        match toks[b_open].text {
            ";" => return,
            "<" => b_open = skip_angles(toks, b_open) + 1,
            "(" | "[" => b_open = skip_delim(toks, b_open) + 1,
            _ => b_open += 1,
        }
    }
    if b_open >= toks.len() {
        return;
    }
    let b_close = skip_delim(toks, b_open);
    let body = &toks[b_open + 1..b_close.min(toks.len())];

    // Inspect each parameter in `(…)`.
    let mut start = p_open + 1;
    while start < p_close {
        let mut end = start;
        let mut colon = None;
        while end < p_close {
            match toks[end].text {
                "," => break,
                ":" if colon.is_none() => {
                    colon = Some(end);
                    end += 1;
                }
                "<" => end = skip_angles(toks, end) + 1,
                "(" | "[" | "{" => end = skip_delim(toks, end) + 1,
                _ => end += 1,
            }
        }
        if let Some(c) = colon
            && toks[c + 1..end].iter().any(|t| t.text == guard.raw_type)
        {
            let pat = &toks[start..c];
            let param_name = match pat {
                [a] if is_ident(a.text) => Some(a.text),
                [mu, a] if mu.text == "mut" && is_ident(a.text) => Some(a.text),
                _ => None,
            };
            let ok = param_name.is_some_and(|pname| {
                if fn_name == guard.forward_fn {
                    is_pure_forward(body, guard.forward_target, pname)
                } else {
                    is_immediately_shadowed(body, guard.view_type, pname)
                }
            });
            if !ok {
                let pname = param_name.unwrap_or("<pattern>");
                out.push((
                    Some(toks[start].line),
                    format!(
                        "function `{fn_name}` uses raw `&{}` parameter `{pname}` outside `mod {}` without immediately shadowing it via `{}::new`",
                        guard.raw_type, m.module, guard.view_type
                    ),
                ));
            }
        }
        start = end + 1;
    }
}

/// Whether `body` is a pure forwarding call `…::<target>(<pname>, …)` where
/// `pname` appears only once (as the first argument to `<target>`).
fn is_pure_forward(body: &[Token<'_>], target: &str, pname: &str) -> bool {
    let uses: Vec<usize> =
        body.iter().enumerate().filter(|(_, t)| t.text == pname).map(|(i, _)| i).collect();
    if uses.len() != 1 {
        return false;
    }
    let u = uses[0];
    u >= 2 && body[u - 1].text == "(" && body[u - 2].text == target
}

/// Whether `pname`'s first occurrence in `body` is a top-level shadowing
/// binding `let <pname> = <view>::new(<pname>, …);` (with no earlier use of
/// `pname` and no other use inside the `new(…)` call).
fn is_immediately_shadowed(body: &[Token<'_>], view: &str, pname: &str) -> bool {
    let mut depth = 0usize;
    let mut i = 0;
    while i < body.len() {
        match body[i].text {
            "{" => {
                depth += 1;
                i += 1;
            }
            "}" => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            "let" if depth == 0 && body.get(i + 1).map(|t| t.text) == Some(pname) => {
                // Expect `let <pname> = <view> :: new ( <pname> , <rest> ) ;`
                let ok_prefix = body.get(i + 2).map(|t| t.text) == Some("=")
                    && body.get(i + 3).map(|t| t.text) == Some(view)
                    && body.get(i + 4).map(|t| t.text) == Some("::")
                    && body.get(i + 5).map(|t| t.text) == Some("new")
                    && body.get(i + 6).map(|t| t.text) == Some("(")
                    && body.get(i + 7).map(|t| t.text) == Some(pname)
                    && body.get(i + 8).map(|t| t.text) == Some(",");
                if !ok_prefix {
                    return false;
                }
                let p_close = skip_delim(body, i + 6);
                let extra_use =
                    body[i + 9..p_close.min(body.len())].iter().any(|t| t.text == pname);
                return !extra_use && body.get(p_close + 1).map(|t| t.text) == Some(";");
            }
            t if t == pname => return false,
            _ => i += 1,
        }
    }
    false
}

/// Check tokens outside all `mod <module> { … }` ranges.
fn check_outside(
    m: &Metered,
    toks: &[Token<'_>],
    ranges: &[(usize, usize, usize)],
    guarded_fields: &BTreeSet<&str>,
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
                if let Some(f) =
                    toks.get(i + 1).map(|n| n.text).filter(|f| guarded_fields.contains(f))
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
            "struct" | "enum" | "union" | "type" => {
                if t.text == "struct"
                    && let Some(ty) = toks
                        .get(i + 1)
                        .map(|n| n.text)
                        .filter(|ty| m.types.iter().any(|e| e.name == *ty))
                {
                    out.push((
                        Some(t.line),
                        format!("defines `struct {ty}` outside `mod {}`", m.module),
                    ));
                }
                if let Some(guard) = &m.raw_guard {
                    let end = skip_item(toks, i, toks.len());
                    if toks[i + 1..end].iter().any(|tok| tok.text == guard.raw_type) {
                        out.push((
                            Some(t.line),
                            format!(
                                "`{}` outside `mod {}` references raw `{}`: wrap it in `{}`",
                                t.text, m.module, guard.raw_type, guard.view_type
                            ),
                        ));
                    }
                }
            }
            "fn" => {
                if let Some(guard) = &m.raw_guard {
                    check_raw_param_fn(m, guard, toks, i, out);
                }
            }
            "impl" if paren_depth == 0 => {
                check_outside_impl(m, toks, i, out);
            }
            _ => {}
        }
        i += 1;
    }
}

/// Check an `impl` item outside `mod <module>` so no metered type gets an
/// `impl` outside its private module.
fn check_outside_impl(
    m: &Metered,
    toks: &[Token<'_>],
    i: usize,
    out: &mut Vec<(Option<usize>, String)>,
) {
    let prev = i.checked_sub(1).and_then(|p| toks.get(p)).map(|t| t.text);
    if matches!(prev, Some(":" | ">" | "," | "(")) {
        return;
    }
    let mut brace = i + 1;
    while brace < toks.len() {
        match toks[brace].text {
            "{" | ";" => break,
            "<" => brace = skip_angles(toks, brace) + 1,
            "(" | "[" => brace = skip_delim(toks, brace) + 1,
            _ => brace += 1,
        }
    }
    if brace >= toks.len() || toks[brace].text != "{" {
        return;
    }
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
        target_slice.iter().map(|t| t.text).find(|ty| m.types.iter().any(|e| e.name == *ty))
    {
        out.push((Some(toks[i].line), format!("implements for `{ty}` outside `mod {}`", m.module)));
    }
}

/// The violations of one metered file's text.
fn check_text(m: &Metered, text: &str) -> Vec<(Option<usize>, String)> {
    let toks = strip_raw_idents(&tokens(text));
    let mut out = Vec::new();
    let ranges = module_ranges(&toks, m.module);
    let names_any_type = toks.iter().any(|t| m.types.iter().any(|e| e.name == t.text));
    // Skip only when BOTH no listed type is named AND `mod <module>` is absent
    // (WP-265 SF-3: renaming a type inside `mod <module>` never disarms the lint).
    if !names_any_type && ranges.is_empty() {
        return out;
    }
    if ranges.is_empty() {
        out.push((
            None,
            format!("has no `mod {}`, which holds its metered views (WP-235 FR2 FU-3)", m.module),
        ));
        return out;
    }
    let mut all_guarded_fields = BTreeSet::new();
    for (idx, &(mod_kw, open, close)) in ranges.iter().enumerate() {
        if idx > 0 {
            out.push((
                Some(toks[mod_kw].line),
                format!("duplicate `mod {}`: keep all metered types in one module", m.module),
            ));
        }
        let (has_pub, has_cfg) = leading_mod_modifiers(&toks, mod_kw);
        if has_pub {
            out.push((
                Some(toks[mod_kw].line),
                format!("`mod {}` must be private (no visibility modifier)", m.module),
            ));
        }
        if has_cfg {
            out.push((
                Some(toks[mod_kw].line),
                format!("`mod {}` must not carry `#[cfg(…)]`", m.module),
            ));
        }
        let fields = check_module(m, &toks, toks[mod_kw].line, open, close, &mut out);
        all_guarded_fields.extend(fields);
    }
    check_outside(m, &toks, &ranges, &all_guarded_fields, &mut out);
    out
}

/// `metered`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for m in METERED {
        if !repo.is_file(m.path) {
            out.push(Violation::new(
                m.path,
                None,
                LINT,
                format!("listed metered file `{}` is missing", m.path),
            ));
            continue;
        }
        let Some(text) = repo.read(m.path) else { continue };
        for (line, message) in check_text(m, &text) {
            out.push(Violation::new(m.path, line, LINT, message));
        }
    }
    out
}
