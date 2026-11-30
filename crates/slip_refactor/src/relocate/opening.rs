//! Who writes a namespace opening, and what its header holds (WP-194 fix round 1,
//! rulings 1, 4 and 5; `docs/design/09-namespace-migration.md` §5.1 M4, §5.3,
//! §9.3; `docs/design/08-transform-api-v1.md` §4.9 rule 4).
//!
//! One predicate decides "this opening is written by an owned macro" for every
//! site that asks: the members fact (`members.rs`), the kind-40 fact
//! (`wrap_meta.rs`), the block-header claims (`plan_blocks`), the wraps
//! (`plan_wraps`) and the shared routine (`plan_wrap_member`). Two sites that
//! decided the same fact with two tests disagreed on M4 (review F1).

use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::lex::{Interner, LexOptions, Lexer, Punct, Std, TokFlags, TokKind};
use slip_kiln::kiln::source::{ExpansionInfo, ExpansionKind, FileId, Loc, SourceManager, Span};

use super::FileCache;
use super::blocks::opening_file_span;

/// Who writes a namespace opening's name, first token and braces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpeningWriter {
    /// Every one of those tokens is a file token: the header and braces are
    /// bytes of the file the opening is in.
    File,
    /// Some of those tokens come from macro expansions, and every such
    /// token's whole expansion chain (the definition it is spelled in, each
    /// macro it went through, and each invocation) is in owned files
    /// (`09` §9.3 row 1).
    OwnedMacro,
    /// Some token comes from a macro expansion whose chain reaches a file that
    /// is not owned (a read-only `INL`, `_LIBCPP_BEGIN_NAMESPACE_STD`), a
    /// scratch buffer (`##`, `#`) or an `#embed`.
    OtherMacro,
}

impl OpeningWriter {
    /// `true` iff the opening is written by an owned macro.
    pub fn is_owned_macro(self) -> bool {
        self == OpeningWriter::OwnedMacro
    }

    /// The writer of an opening some of whose tokens `self` writes and the rest
    /// `other` (nested-form components sharing one brace pair): the least
    /// trusted of the two.
    #[must_use]
    pub fn join(self, other: OpeningWriter) -> OpeningWriter {
        match (self, other) {
            (OpeningWriter::OtherMacro, _) | (_, OpeningWriter::OtherMacro) => {
                OpeningWriter::OtherMacro
            }
            (OpeningWriter::OwnedMacro, _) | (_, OpeningWriter::OwnedMacro) => {
                OpeningWriter::OwnedMacro
            }
            _ => OpeningWriter::File,
        }
    }
}

/// The bound on the locations [`chain_owned`] visits for one token: a chain
/// longer than this is not proved owned.
const CHAIN_STEPS: usize = 256;

/// Classifies the opening with declaration location `decl_loc` and extent `ext`.
///
/// The tokens read are the name (`decl_loc`, `ext.name.lo`), the first token
/// (`ext.full.lo`) and both braces (`ext.body.lo`, `ext.body.hi`).
pub(crate) fn opening_writer(
    sm: &SourceManager,
    decl_loc: Loc,
    ext: &DeclExtent,
    file_cache: &mut FileCache<'_>,
) -> OpeningWriter {
    let mut any_macro = false;
    for l in [decl_loc, ext.name.lo, ext.full.lo, ext.body.lo, ext.body.hi] {
        if !l.is_macro() {
            continue;
        }
        any_macro = true;
        if !chain_owned(sm, l, file_cache) {
            return OpeningWriter::OtherMacro;
        }
    }
    if any_macro { OpeningWriter::OwnedMacro } else { OpeningWriter::File }
}

/// `true` iff every location `loc` reaches through its expansion chain is a
/// location in an owned file: the spelling of each step (a macro definition's
/// body, or a macro argument as written) and each step's expansion (the
/// invocation, itself possibly inside another macro body).
pub(crate) fn chain_owned(sm: &SourceManager, loc: Loc, file_cache: &mut FileCache<'_>) -> bool {
    let mut work = vec![loc];
    let mut steps = 0usize;
    while let Some(l) = work.pop() {
        steps += 1;
        if steps > CHAIN_STEPS || !l.is_valid() {
            return false;
        }
        if !l.is_macro() {
            match sm.offset_of(l) {
                Some((f, _)) if file_cache.is_owned(f) => continue,
                _ => return false,
            }
        }
        let Some(e) = sm.expansion_info(l) else {
            return false;
        };
        if matches!(e.kind, ExpansionKind::Embed) {
            return false;
        }
        work.push(sm.immediate_spelling_loc(l));
        work.push(e.expansion.lo);
    }
    true
}

/// One token of an owned macro's namespace header (`[inline] namespace a::b {`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderTok {
    /// `inline`.
    Inline,
    /// `namespace`.
    Namespace,
    /// A component name; `is_root` marks the token the migration renames.
    Name { text: Vec<u8>, is_root: bool },
    /// `::`.
    ColonColon,
    /// `{`.
    LBrace,
}

/// The header of an opening written by an owned macro, as tokens, when it is
/// exactly `[inline] namespace name {` or its nested form
/// `[inline] namespace a::[inline] b {` (ruling 4): the first token, the name
/// tokens and the opening brace are spelled in one owned macro definition's
/// body, in one expansion, and nothing else lies between them. `None` for any
/// other header (an attribute, a nested macro, a token from an argument), which
/// a wrap must refuse rather than respell (`macro_body`).
///
/// `root_name_decl` names the component whose token is marked `is_root`; with
/// `None` no token is marked.
///
/// The caller has classified the opening as [`OpeningWriter::OwnedMacro`].
pub(crate) fn owned_macro_header(
    sm: &SourceManager,
    ast: &Ast,
    ext: &DeclExtent,
    root_name_decl: Option<DeclId>,
) -> Option<Vec<HeaderTok>> {
    let first = ext.full.lo;
    let brace = ext.body.lo;
    if !first.is_macro() || !brace.is_macro() {
        return None;
    }
    // One expansion of one macro: the same invocation range and macro (an
    // expansion is recorded as one entry per spelled range, so two tokens of one
    // body may sit in two entries).
    let e_first = sm.expansion_info(first)?;
    let e_brace = sm.expansion_info(brace)?;
    let same_expansion =
        |e: &ExpansionInfo| e.expansion == e_first.expansion && e.kind == e_first.kind;
    if !same_expansion(&e_brace) || !matches!(e_first.kind, ExpansionKind::Macro { .. }) {
        return None;
    }
    let s_first = sm.immediate_spelling_loc(first);
    let s_brace = sm.immediate_spelling_loc(brace);
    if s_first.is_macro() || s_brace.is_macro() {
        return None;
    }
    let (f1, lo) = sm.offset_of(s_first)?;
    let (f2, blo) = sm.offset_of(s_brace)?;
    if f1 != f2 || lo > blo {
        return None;
    }
    let text = sm.text(f1);
    if text.as_bytes().get(blo as usize) != Some(&b'{') {
        return None;
    }
    let root_off = match root_name_decl {
        Some(r) => {
            let rext = ast.decl_extents.get(r)?;
            let n = rext.name.lo;
            if !n.is_macro() || !same_expansion(&sm.expansion_info(n)?) {
                return None;
            }
            let sn = sm.immediate_spelling_loc(n);
            let (fr, off) = sm.offset_of(sn)?;
            if fr != f1 {
                return None;
            }
            Some(off)
        }
        None => None,
    };
    let slice = text.get(lo as usize..=blo as usize)?;
    let toks = lex_slice(slice)?;
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0usize;
    // `[inline] namespace`
    if toks.get(i).is_some_and(|t| t.text == "inline") {
        out.push(HeaderTok::Inline);
        i += 1;
    }
    if toks.get(i).is_none_or(|t| t.text != "namespace") {
        return None;
    }
    out.push(HeaderTok::Namespace);
    i += 1;
    let mut root_seen = root_off.is_none();
    loop {
        // `[inline] name`
        if !out.is_empty()
            && matches!(out.last(), Some(HeaderTok::ColonColon))
            && toks.get(i).is_some_and(|t| t.text == "inline")
        {
            out.push(HeaderTok::Inline);
            i += 1;
        }
        let t = toks.get(i)?;
        if !matches!(t.kind, TokKind::Identifier(_)) || is_reserved_word(t.text) {
            return None;
        }
        let is_root = root_off.is_some_and(|r| lo + t.lo == r);
        root_seen |= is_root;
        out.push(HeaderTok::Name { text: t.text.as_bytes().to_vec(), is_root });
        i += 1;
        let t = toks.get(i)?;
        match t.kind {
            TokKind::Punct(Punct::ColonColon) => {
                out.push(HeaderTok::ColonColon);
                i += 1;
            }
            TokKind::Punct(Punct::LBrace) => {
                out.push(HeaderTok::LBrace);
                i += 1;
                break;
            }
            _ => return None,
        }
    }
    (i == toks.len() && root_seen).then_some(out)
}

/// The file range a wrap replaces when it respells an opening's name in a copy
/// of its header (`08` §4.9 rule 2; WP-194 fix round 1, ruling 4): the name
/// token itself when it is a file token, or the invocation of an object-like
/// macro whose replacement list is exactly the name (`#define NSNAME legacy`,
/// `namespace NSNAME {`), so that replacing the invocation by a name writes
/// the source's bytes and nothing else. `None` for a name from a macro argument,
/// from a nested macro, or from a macro that writes more than the name (an
/// attribute, the brace): a copy of such a header would drop or repeat bytes.
///
/// Who may be edited (the macro's ownership) is the caller's: the opening's
/// [`OpeningWriter`].
pub(crate) fn name_copy_range(sm: &SourceManager, name: Span) -> Option<(FileId, u64, u64)> {
    let range = opening_file_span(sm, name)?;
    if !name.lo.is_macro() {
        return Some(range);
    }
    let e = sm.expansion_info(name.lo)?;
    if !matches!(e.kind, ExpansionKind::Macro { .. })
        || e.expansion.lo.is_macro()
        || e.expansion.hi.is_macro()
    {
        return None;
    }
    let sp = sm.immediate_spelling_loc(name.lo);
    if sp.is_macro() {
        return None;
    }
    let (df, doff) = sm.offset_of(sp)?;
    let text = sm.text(df);
    let doff = doff as usize;
    let line_lo = text.get(..doff)?.rfind('\n').map_or(0, |k| k + 1);
    let line_hi = text.get(doff..)?.find('\n').map_or(text.len(), |k| doff + k);
    let line = text.get(line_lo..line_hi)?;
    if line.trim_end().ends_with('\\') {
        return None;
    }
    // `# define MACRO name`: four tokens, the last the name's spelling. A
    // function-like macro has more.
    let toks = lex_slice(line)?;
    let [hash, define, mac, repl] = toks.as_slice() else {
        return None;
    };
    if hash.kind != TokKind::Punct(Punct::Hash)
        || define.text != "define"
        || line_lo + repl.lo as usize != doff
    {
        return None;
    }
    // The invocation's bytes are exactly the macro's name.
    let (f, lo, hi) = range;
    (sm.text(f).get(lo as usize..hi as usize) == Some(mac.text)).then_some(range)
}

/// `true` iff a wrap may copy the header of the opening with extent `ext`,
/// starting at `open_offset` in `open_file`, with its name respelled: its
/// brace is a file byte and its name has a [`name_copy_range`] in the header.
/// The other header test of ruling 4, with [`owned_macro_header`]; `plan_wrap`
/// asks the same two (`header_source`).
pub(crate) fn header_copyable(
    sm: &SourceManager,
    ext: &DeclExtent,
    open_file: FileId,
    open_offset: u64,
) -> bool {
    if ext.body.lo.is_macro() {
        return false;
    }
    let Some((bf, blo, _)) = opening_file_span(sm, ext.body) else {
        return false;
    };
    bf == open_file
        && sm.text(bf).as_bytes().get(blo as usize) == Some(&b'{')
        && name_copy_range(sm, ext.name)
            .is_some_and(|(nf, nlo, nhi)| nf == open_file && open_offset <= nlo && nhi <= blo)
}

/// The note of a `macro_body` refusal of an opening written by an owned macro
/// whose header is not exact (ruling 4): the header as the macro spells it, from
/// its first token to its brace, whitespace collapsed; `None` when the two are
/// not spelled in one file.
pub(crate) fn macro_header_note(sm: &SourceManager, ext: &DeclExtent) -> Option<Vec<u8>> {
    let mut s_first = ext.full.lo;
    let mut s_brace = ext.body.lo;
    for _ in 0..CHAIN_STEPS {
        if !s_first.is_macro() {
            break;
        }
        s_first = sm.immediate_spelling_loc(s_first);
    }
    for _ in 0..CHAIN_STEPS {
        if !s_brace.is_macro() {
            break;
        }
        s_brace = sm.immediate_spelling_loc(s_brace);
    }
    let (f1, lo) = sm.offset_of(s_first)?;
    let (f2, blo) = sm.offset_of(s_brace)?;
    if f1 != f2 || lo > blo {
        return None;
    }
    let slice = sm.text(f1).get(lo as usize..=blo as usize)?;
    let spelled = slice.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(
        format!(
            "the header the owned macro writes, `{spelled}`, is not exactly \
             `[inline] namespace name {{` (WP-194 fix round 1, ruling 4)"
        )
        .into_bytes(),
    )
}

/// `true` iff `text[open_offset..body_lo)` (a namespace header in its file)
/// holds a preprocessing directive: a `#` that is the first token of its line
/// (ruling 5). Comments and line splices are read as the lexer reads them.
pub(crate) fn header_has_directive(text: &str, open_offset: u64, body_lo: u64) -> bool {
    let Some(slice) = text.get(open_offset as usize..body_lo as usize) else {
        return true;
    };
    if !slice.contains('#')
        && !slice.contains("%:")
        && !slice.contains("_Pragma")
        && !slice.contains("__pragma")
    {
        return false;
    }
    let Some(toks) = lex_slice(slice) else {
        return true;
    };
    // The slice's first token is the header's own first token (`namespace`,
    // `inline` or an attribute), never a `#`; the lexer marks it as starting a
    // line because the slice starts there, so it is skipped. A `_Pragma`
    // operator is a directive written inline (`[cpp.pragma.op]`): copying it
    // repeats it, as copying `#pragma push_macro` does.
    toks.iter().skip(1).any(|t| {
        (t.kind == TokKind::Punct(Punct::Hash) && t.start_of_line)
            || (matches!(t.kind, TokKind::Identifier(_))
                && matches!(t.text, "_Pragma" | "__pragma"))
    })
}

/// One lexed token of a slice: its kind, its byte range in the slice, its text
/// and whether it starts a line.
struct SliceTok<'s> {
    kind: TokKind,
    lo: u32,
    text: &'s str,
    start_of_line: bool,
}

/// Lexes `slice` as C++26 preprocessing tokens. `None` if a token's range
/// cannot be read back.
fn lex_slice(slice: &str) -> Option<Vec<SliceTok<'_>>> {
    let vsm = SourceManager::new();
    let vfile: FileId = vsm.add_virtual("<ns-header>", slice.to_owned()).ok()?;
    let interner = Interner::new();
    let base = vsm.loc(vfile, 0);
    let mut lx = Lexer::new(&vsm, &interner, vfile, base, LexOptions::new(Std::Cxx26));
    let mut out = Vec::new();
    loop {
        let tok = lx.next();
        if tok.kind == TokKind::Eof {
            break;
        }
        let (_, lo) = vsm.offset_of(tok.span.lo)?;
        let (_, hi) = vsm.offset_of(tok.span.hi)?;
        let text = slice.get(lo as usize..hi as usize)?;
        out.push(SliceTok {
            kind: tok.kind,
            lo,
            text,
            start_of_line: tok.flags.contains(TokFlags::START_OF_LINE),
        });
    }
    Some(out)
}

/// Words that lex as identifiers but cannot be a namespace's name here.
fn is_reserved_word(text: &str) -> bool {
    matches!(text, "inline" | "namespace" | "export" | "extern")
}

/// Whether opening `d` writes `inline` ([namespace.def]: required on the original
/// definition, optional on a later one), in the token stream the parser read:
/// the token at the opening's start (`inline namespace v1 {`, `INL namespace v1 {`
/// with `INL` expanding to `inline`), or before it, or, for a later component of a
/// nested form (`namespace a::inline b {`), the token before the name. Kiln's AST
/// records the namespace's semantic `inline` on every redeclaration, not the
/// keyword each opening wrote, so this asks Kiln's token kinds through
/// [`slip_kiln::Tokens`]; who writes the keyword is [`opening_writer`]'s question.
/// WP-194 fix round 2, class A: this replaces a re-lex of the header's bytes in
/// `wrap.rs` (a second reader).
pub(super) fn opening_writes_inline(unit: &Unit<'_>, d: DeclId) -> bool {
    let ast = unit.ast();
    let Some(ext) = ast.decl_extents.get(d) else { return false };
    let Some(kw) = unit.interner().get("inline") else { return false };
    let toks = unit.tokens();
    let is_inline = |k: Option<TokKind>| k == Some(TokKind::Identifier(kw));
    if ext.qual.is_valid() {
        return is_inline(toks.expanded_kinds_around(ext.name.lo, ext.name.hi).0);
    }
    is_inline(toks.kind_of(ext.full.lo))
        || is_inline(toks.expanded_kinds_around(ext.full.lo, ext.full.hi).0)
}
