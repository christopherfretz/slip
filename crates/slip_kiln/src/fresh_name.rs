//! Whether the name of a rename is fresh to a unit, by the front end's
//! records of it (`spec/landed/verify/WP-948.md`).
//!
//! A rename of one entity from A to B leaves every other fact of a unit
//! alone when, in the unit's parse of the image,
//!
//! - **N1** every written B is a token of the rename,
//! - **N2** every written A is a non-dependent reference to a recorded entity
//!   or a declaration outside every template, and no written B is dependent,
//!   so that no instantiation looks either up later, and
//! - **N3** the front end has no fixed meaning for either name: it looks
//!   neither up without a token, and neither is a keyword, a builtin or the
//!   like, by its own table for the unit's options.
//!
//! When the renamed entity is a **namespace**, a dependent A and an A declared
//! in a template hold too: a lookup that an instantiation does is one of a
//! member or by a call's arguments, and neither finds a namespace. An A that
//! the tables take for nothing they can name leaves N2 unknown
//! (`spec/landed/edits/WP-998.md` §7).
//!
//! The names are the front end's. Its lexer says where a file that the unit
//! read has an identifier A or B; its preprocessing record says what became of
//! each such token (`PpRecord::fates`, a closed list) and which tokens a paste
//! made; its written-reference and declaration-extent tables say what the
//! parser took a delivered token for. An A or B that no parser received takes
//! part in no lookup: it is counted and otherwise left out. So is an A or B
//! that a macro makes a string of, and one that a macro pastes to a name that
//! is neither, unless the rename wrote it: the made token is the same in the
//! source. One that acts on the unit without an entry of the tables (a
//! macro's name, a directive, a label, a symbol name) fails the condition
//! [`FreshName::records`], and so does every token whose way the records do
//! not tell. Three words with the
//! letters are no use of the name at all: the header name of an inclusion,
//! which is a file's, a parameter of a macro, and the operand of a feature test
//! (`__has_attribute(A)`), which is an attribute's, a builtin's or the like
//! (`spec/landed/verify/WP-1079.md`).

use std::collections::BTreeSet;

use kiln_ast::attr::AttrKind;
use kiln_ast::decl::{DeclFlags, DeclKind};
use kiln_ast::ids::DeclId;
use kiln_ast::linkage::LanguageLinkage;
use kiln_ast::names::DeclNameKind;
use kiln_ast::written_refs::{REF_DEPENDENT, REF_UNRESOLVED, RefRole, WrittenRef};
use kiln_lex::{LexMode, Lexer, Std, Symbol, TokKind};
use kiln_parse::ParseOptions;
use kiln_parse::fixed_names::{NameClass, classify};
use kiln_pp::{Builtin, ExpIx, Fate, PpRecord};
use kiln_source::{FileId, Loc, SourceManager, Span};
use slip_model::fresh_name::{FreshCondition, FreshName, FreshState};

use crate::Unit;
use crate::linker_strings::symbol_text;
use crate::readings::{InstanceKind, Lexes, Readings};

/// The fixed meanings that `spelling` has in the front end's own table for a
/// parse with `options`: empty when the name is free, `None` when the table
/// cannot be asked, because the parse kept no options or the spelling is no
/// identifier. Nothing may take `None` for free.
///
/// The one place that asks. Slip has no list of such names.
pub fn fixed_names(spelling: &str, options: Option<&ParseOptions>) -> Option<BTreeSet<NameClass>> {
    let identifier = !spelling.starts_with(|c: char| c.is_ascii_digit())
        && !spelling.is_empty()
        && spelling.chars().all(|c| c == '_' || c == '$' || c.is_alphanumeric());
    options.filter(|_| identifier).map(|options| classify(spelling, options))
}

/// An identifier A or B of a file: its bytes, and whether it is B.
type Token = (u32, u32, bool);
/// A string literal with the letters of A or B: its start, and whether of B.
type Literal = (u32, bool);

const UNTOLD: &str = "the preprocessing record does not say what became of the name";
const PASTED: &str = "a macro pastes the name to another token";
const DIRECTIVE: &str = "a directive names it";
const TESTED: &str = "a feature test asks for a token of the rename";

/// The extents of directives that a name's letters are looked up in.
struct Directives {
    /// The header names of the inclusions, or the invocations that made them.
    headers: Vec<Span>,
    /// The directives whose strings name a file and nothing else: the
    /// inclusions, the conditions and the line markers. The record has no row
    /// for any other directive, so its strings count as a pragma's.
    files: Vec<Span>,
    /// The definitions, with their index.
    defs: Vec<(Loc, Loc, kiln_pp::DefIx)>,
}

impl Directives {
    fn of(pp: &PpRecord) -> Directives {
        let mut headers: Vec<Span> =
            pp.incs().iter().filter(|i| !i.written.is_empty()).map(|i| i.name).collect();
        let mut files: Vec<Span> = (pp.incs().iter().map(kiln_pp::Inclusion::directive))
            .chain(pp.conds().iter().map(kiln_pp::Conditional::directive))
            .chain(pp.line_directives().iter().map(kiln_pp::LineDirective::directive))
            .collect();
        let mut defs: Vec<_> = (pp.defs().iter().enumerate())
            .filter(|(_, d)| d.hash.is_valid() && d.end.is_valid())
            .map(|(i, d)| (d.hash, d.end, kiln_pp::DefIx::from_index(i)))
            .collect();
        headers.sort_unstable_by_key(|s| s.lo);
        files.sort_unstable_by_key(|s| s.lo);
        defs.sort_unstable_by_key(|&(lo, ..)| lo);
        Directives { headers, files, defs }
    }

    /// The definition that `at` is written in.
    fn def(&self, at: Loc) -> Option<kiln_pp::DefIx> {
        self.defs[..self.defs.partition_point(|&(lo, ..)| lo <= at)]
            .last()
            .filter(|&&(_, end, _)| at < end)
            .map(|&(.., d)| d)
    }
}

/// What the rename says of itself.
pub struct Rename<'a> {
    /// The name before (A) and after (B), as identifiers.
    pub was: &'a str,
    pub now: &'a str,
    /// The renamed entity is a namespace.
    pub namespace: bool,
    /// Whether bytes `lo..hi` of the file at this real path (its name when it
    /// is not on a disk) are a token that the rename wrote.
    pub wrote: &'a dyn Fn(&[u8], u64, u64) -> bool,
}

impl std::fmt::Debug for Rename<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rename")
            .field("was", &self.was)
            .field("now", &self.now)
            .field("namespace", &self.namespace)
            .finish()
    }
}

/// A token A or B that the parser received.
struct Delivered {
    /// Where the parser received it.
    at: Loc,
    /// Where it is written: itself in a file, or the invocation that made it.
    from: Loc,
    /// It is B.
    new: bool,
    /// The rename wrote it.
    written: bool,
    /// What the tables take it for: the entries that start at it, and those
    /// that only contain it (`operator A`, `~A`).
    exact: Vec<Taken>,
    around: Vec<Taken>,
}

/// What the tables take a delivered token for.
#[derive(Clone, Copy)]
enum Taken {
    Reference(WrittenRef),
    Declaration(DeclId),
}

/// The facts of `unit` about the rename. No parse says what the findings are:
/// `keys` and `beside` are 0, and `others` holds.
pub fn facts(unit: &Unit<'_>, rename: &Rename<'_>) -> FreshName {
    let mut f = Facts {
        unit,
        rename,
        was: unit.interner().intern(rename.was),
        now: unit.interner().intern(rename.now),
        delivered: Vec::new(),
        operator: false,
        out: FreshName {
            keys: 0,
            beside: 0,
            was: rename.was.to_owned(),
            now: rename.now.to_owned(),
            n1: FreshCondition::holds(),
            n2: FreshCondition::holds(),
            n3: FreshCondition::holds(),
            records: FreshCondition::holds(),
            others: FreshCondition::holds(),
            skipped_group: 0,
            unexpanded_body: 0,
            dropped_argument: 0,
            stringized: 0,
            pasted: 0,
            feature_test: 0,
        },
    };
    f.unit_as_a_whole();
    if let Some(pp) = unit.pp_record() {
        f.macros(pp);
        f.written(pp);
        f.symbols();
        f.made(pp);
        f.delivered.sort_by_key(|d| d.at);
        f.take();
        f.judge();
    }
    f.fixed();
    f.out
}

struct Facts<'a, 'u> {
    unit: &'a Unit<'u>,
    rename: &'a Rename<'a>,
    was: Symbol,
    now: Symbol,
    delivered: Vec<Delivered>,
    /// The renamed entity is a function named by an operator or by a type.
    operator: bool,
    out: FreshName,
}

/// Which condition a name fails.
#[derive(Clone, Copy)]
enum Which {
    N1,
    N2,
    Records,
}

impl Facts<'_, '_> {
    /// Notes that the name written at `at` fails `which`, unless one did
    /// before.
    fn fail(&mut self, which: Which, why: &str, new: bool, at: Option<Loc>) {
        self.unheld(which, FreshState::Fails, why, new, at);
    }

    /// Notes that `which` is not held, unless it was not before.
    fn unheld(&mut self, which: Which, state: FreshState, why: &str, new: bool, at: Option<Loc>) {
        let name = if new { self.rename.now } else { self.rename.was };
        let place = at.and_then(|at| self.place(at));
        let c = match which {
            Which::N1 => &mut self.out.n1,
            Which::N2 => &mut self.out.n2,
            Which::Records => &mut self.out.records,
        };
        if c.is_held() {
            *c = FreshCondition::bare(state, why, name);
            if let Some((file, line, column)) = place {
                (c.file, c.line, c.column) = (file, line, column);
            }
        }
    }

    /// The unit is not one the rule covers, for a reason that is no name.
    fn unfit(&mut self, why: &str) {
        if self.out.records.is_held() {
            self.out.records = FreshCondition::bare(FreshState::Fails, why, "");
        }
    }

    fn place(&self, at: Loc) -> Option<(Vec<u8>, u64, u64)> {
        let at = self.unit.sm().line_col(at)?;
        let path = self.path(at.file);
        (!path.is_empty()).then(|| (path, u64::from(at.line), u64::from(at.col)))
    }

    /// The file's real path, or its name when it is not on a disk.
    fn path(&self, file: FileId) -> Vec<u8> {
        self.unit
            .real_path(file)
            .map_or_else(|| self.unit.sm().file_name(file).as_bytes().to_vec(), <[u8]>::to_vec)
    }

    /// N3. A fixed meaning of either name decides before what is unknown.
    fn fixed(&mut self) {
        let unknown = |why, name| FreshCondition::bare(FreshState::Unknown, why, name);
        for name in [self.rename.was, self.rename.now] {
            match fixed_names(name, self.unit.parse_options()) {
                None if self.out.n3.is_held() => {
                    let why = "the front end's table of fixed names cannot be asked for it";
                    self.out.n3 = unknown(why, name);
                }
                Some(classes) if !classes.is_empty() => {
                    let classes: Vec<_> = classes.iter().map(|c| format!("{c:?}")).collect();
                    let why =
                        format!("the front end has a fixed meaning for it: {}", classes.join(", "));
                    self.out.n3 = FreshCondition::bare(FreshState::Fails, &why, name);
                    return;
                }
                _ => {}
            }
        }
        if self.operator && self.out.n3.is_held() {
            let why = "the front end's table is not asked about an operator or a conversion";
            self.out.n3 = unknown(why, self.rename.now);
        }
    }

    /// The conditions on the unit that are about no written name.
    fn unit_as_a_whole(&mut self) {
        let ast = self.unit.ast();
        if self.unit.errors() != 0 {
            self.unfit("the unit has an error");
        }
        if !ast.written_refs.is_on() || !ast.decl_extents.is_on() {
            self.unfit("the front end recorded no written names");
        }
        if !ast.written_refs.unrecorded().is_empty() {
            self.unfit("a part of the unit has no recorded names");
        }
        if !matches!(
            self.unit.tokens().lex_options().std,
            Std::Cxx98
                | Std::Cxx03
                | Std::Cxx11
                | Std::Cxx14
                | Std::Cxx17
                | Std::Cxx20
                | Std::Cxx23
        ) || ast.lang_c
        {
            self.unfit("the unit's language is not C++ below C++26");
        }
        for (kind, why) in [
            // `weakref("s")` is an alias too.
            (AttrKind::WEAKREF, "a weakref attribute names a symbol"),
            (AttrKind::ALIAS, "an alias attribute names a symbol"),
            (AttrKind::IFUNC, "an ifunc attribute names a symbol"),
        ] {
            if ast.attrs.has_kind(kind) {
                self.unfit(why);
            }
        }
        if self.unit.pp_record().is_none() {
            self.unfit("the front end recorded no preprocessing");
        }
    }

    fn is_new(&self, name: Symbol) -> Option<bool> {
        if name == self.now { Some(true) } else { (name == self.was).then_some(false) }
    }

    /// A macro named A or B, wherever it comes from (a file, the command
    /// line, the front end itself).
    fn macros(&mut self, pp: &PpRecord) {
        for d in pp.defs() {
            if let Some(new) = self.is_new(d.def.name()) {
                self.fail(Which::Records, "a macro has the name", new, valid(d.hash));
            }
        }
        for u in pp.undefs() {
            if let Some(new) = self.is_new(u.name) {
                self.fail(Which::Records, "a macro has the name", new, valid(u.name_loc));
            }
        }
    }

    /// Every identifier A or B of every file the unit read, in each reading
    /// of the file.
    fn written(&mut self, pp: &PpRecord) {
        let readings = Readings::of(self.unit);
        if !readings.is_complete() || !readings.unattributed().is_empty() {
            self.unfit("the preprocessing record is not complete");
            return;
        }
        let directives = Directives::of(pp);
        for file in readings.files().collect::<Vec<_>>() {
            // The bytes of an `#embed` are data, no names. The front end only
            // identifies such a file, and an imported one: it has no text.
            let instances = readings.instances(file);
            if instances.iter().any(|i| i.kind == InstanceKind::Imported) {
                self.unfit("a file was imported");
                continue;
            }
            if instances.iter().all(|i| i.kind == InstanceKind::Embedded) {
                continue;
            }
            let (tokens, literals) = self.lex(file);
            for (i, instance) in instances.iter().enumerate() {
                if instance.kind == InstanceKind::Embedded {
                    continue;
                }
                self.literals(pp, &directives, instance.base, &literals);
                for &(lo, hi, new) in &tokens {
                    match readings.lexes(file, i, u64::from(lo), u64::from(hi)) {
                        Lexes::None => {
                            self.out.skipped_group += 1;
                            continue;
                        }
                        Lexes::Opaque => {
                            let why = "the preprocessing record is not complete";
                            self.fail(Which::Records, why, new, None);
                            continue;
                        }
                        Lexes::Some => {}
                    }
                    let at = instance.base.with_offset(lo);
                    self.one_written(pp, &directives, at, (file, lo, hi), new);
                }
            }
        }
        for (file, base) in self.buffers(pp) {
            let (tokens, literals) = self.lex(file);
            self.literals(pp, &directives, base, &literals);
            for (lo, hi, new) in tokens {
                self.one_written(pp, &directives, base.with_offset(lo), (file, lo, hi), new);
            }
        }
    }

    /// The buffers that are no file and define a macro (the front end's own
    /// definitions and those of the command line), each with the location of
    /// its byte 0. No reading has them.
    fn buffers(&mut self, pp: &PpRecord) -> Vec<(FileId, Loc)> {
        let mut out = Vec::new();
        for d in pp.defs().iter().filter(|d| !d.source.is_file() && !d.def.is_builtin()) {
            let Some((file, offset)) = self.unit.sm().offset_of(d.hash) else {
                let why = "the preprocessing record does not say where a macro is written";
                self.unfit(why);
                continue;
            };
            let buffer = (file, Loc::from_raw(d.hash.to_raw() - offset));
            if !out.contains(&buffer) {
                out.push(buffer);
            }
        }
        out
    }

    /// The string literals with the letters of a name, in the text at `base`:
    /// the operand of a `_Pragma`, or a macro's name in a `#pragma push_macro`.
    fn literals(&mut self, pp: &PpRecord, directives: &Directives, base: Loc, found: &[Literal]) {
        for &(lo, new) in found {
            let at = base.with_offset(lo);
            for (of, fate) in pp.fates(self.unit.sm(), at) {
                let names = match fate {
                    Fate::Directive { .. } => !within(&directives.files, self.read_at(pp, at, of)),
                    Fate::Unrecorded => true,
                    _ => false,
                };
                if names {
                    self.fail(Which::Records, DIRECTIVE, new, Some(at));
                }
            }
        }
    }

    /// A string can be the name of a symbol, and no record leads from the text
    /// that the linker or the assembler gets to the tokens that made it. So
    /// with an operand of `#` or `##` left out, all such text is asked for the
    /// names, written or made alike. `alias`, `ifunc` and `weakref` need no
    /// question: `unit_as_a_whole` refuses each.
    fn symbols(&mut self) {
        if self.out.stringized + self.out.pasted == 0 {
            return;
        }
        for (name, new) in [(self.rename.was, false), (self.rename.now, true)] {
            if let Some(at) = symbol_text(self.unit.ast(), name) {
                let why = "an asm label or the text of an asm names it";
                self.fail(Which::Records, why, new, valid(at));
            }
        }
    }

    /// Where the token written at `at` was read: there, or, in a replacement
    /// list, where the expansion `of` was invoked.
    fn read_at(&self, pp: &PpRecord, at: Loc, of: Option<ExpIx>) -> Loc {
        of.map_or(at, |e| self.unit.sm().expansion_loc(pp.exp(e).name))
    }

    /// What became of the token written at `at`.
    fn one_written(
        &mut self,
        pp: &PpRecord,
        directives: &Directives,
        at: Loc,
        (file, lo, hi): (FileId, u32, u32),
        new: bool,
    ) {
        let written = (self.rename.wrote)(&self.path(file), u64::from(lo), u64::from(hi));
        if let Some(d) = directives.def(at) {
            let def = &pp.def(d).def;
            if def.span().lo == at {
                // `macros` has it.
                return;
            }
            if def.params().contains(if new { &self.now } else { &self.was }) {
                // The parameter, there and in the whole replacement list.
                if written {
                    let why = "a macro's parameter takes a token of the rename";
                    self.fail(Which::N1, why, new, Some(at));
                }
                return;
            }
            if pp.expansions_of(d).next().is_none() {
                self.out.unexpanded_body += 1;
                return;
            }
        }
        let fates: Vec<_> = pp.fates(self.unit.sm(), at).collect();
        if fates.is_empty() {
            self.fail(Which::Records, UNTOLD, new, Some(at));
        } else if fates.iter().all(|(_, f)| matches!(f, Fate::Dropped { .. })) {
            self.out.dropped_argument += 1;
        }
        let (mut stringized, mut pasted, mut tested) = (false, false, false);
        for (of, fate) in fates {
            if is_header_name(pp, &directives.headers, self.read_at(pp, at, of), fate) {
                continue;
            }
            let why = match fate {
                _ if is_feature_operand(self.unit.sm(), pp, fate) => {
                    if !written {
                        tested = true;
                        continue;
                    }
                    TESTED
                }
                Fate::Delivered { at: got } => {
                    self.deliver(got, at, new, written);
                    continue;
                }
                Fate::Dropped { .. } => continue,
                Fate::Stringized { made } => match self.use_of_made(pp, directives, made, true) {
                    None => {
                        stringized = true;
                        continue;
                    }
                    Some(why) => why,
                },
                Fate::Pasted { made } if !written => {
                    match self.use_of_made(pp, directives, made, false) {
                        None => {
                            pasted = true;
                            continue;
                        }
                        Some(why) => why,
                    }
                }
                Fate::Pasted { .. } => PASTED,
                Fate::Invoked { .. } => "the preprocessor consumed the name",
                Fate::Directive { .. } => DIRECTIVE,
                Fate::Unrecorded => UNTOLD,
            };
            self.fail(Which::Records, why, new, Some(at));
        }
        self.out.stringized += u64::from(stringized);
        self.out.pasted += u64::from(pasted);
        self.out.feature_test += u64::from(tested);
    }

    /// Why the token made at `made` of an A or B, or one made of it by further
    /// pastes, is a use of the name: it is spelled A or B, or it is a string
    /// that a directive reads as one reads the operand of a `_Pragma`. `None`
    /// when it is no use. `string`: the token is a string literal, and so is
    /// what a paste makes of it (`L ## #x`).
    fn use_of_made(
        &self,
        pp: &PpRecord,
        directives: &Directives,
        made: Loc,
        string: bool,
    ) -> Option<&'static str> {
        let sm = self.unit.sm();
        let (mut todo, mut seen) = (vec![(made, string)], Vec::new());
        while let Some((made, string)) = todo.pop() {
            if seen.contains(&(made, string)) {
                continue;
            }
            seen.push((made, string));
            match pp.made_text(sm, made) {
                Some(text) if text == self.rename.was || text == self.rename.now => {
                    return Some("a macro pastes the name into the old or the new name");
                }
                Some(_) => {}
                None => return Some(UNTOLD),
            }
            let fates = pp.fates_of_made(sm, made);
            if fates.len() == 0 {
                return Some(UNTOLD);
            }
            for fate in fates {
                match fate {
                    Fate::Delivered { .. } | Fate::Dropped { .. } | Fate::Invoked { .. } => {}
                    Fate::Stringized { made } => todo.push((made, true)),
                    Fate::Pasted { made } => todo.push((made, string)),
                    Fate::Directive { .. } => {
                        if string && !within(&directives.files, sm.expansion_loc(made)) {
                            return Some(DIRECTIVE);
                        }
                    }
                    Fate::Unrecorded => return Some(UNTOLD),
                }
            }
        }
        None
    }

    fn deliver(&mut self, at: Loc, from: Loc, new: bool, written: bool) {
        self.delivered.push(Delivered {
            at,
            from,
            new,
            written,
            exact: Vec::new(),
            around: Vec::new(),
        });
    }

    /// The tokens A and B that a paste made.
    fn made(&mut self, pp: &PpRecord) {
        let sm = self.unit.sm();
        for made in pp.mades() {
            let new = match pp.made_text(sm, made) {
                Some(text) if text == self.rename.now => true,
                Some(text) if text == self.rename.was => false,
                _ => continue,
            };
            for fate in pp.fates_of_made(sm, made) {
                match fate {
                    Fate::Delivered { at } => self.deliver(at, made, new, false),
                    Fate::Dropped { .. } => {}
                    _ => self.fail(Which::Records, "a macro pastes the name", new, Some(made)),
                }
            }
        }
    }

    /// The identifiers A and B of `file`, as the front end's lexer lexes it:
    /// `(lo, hi, is B)`; and the string literals that hold the letters of
    /// one, in whatever word: `(lo, is B)`.
    fn lex(&self, file: FileId) -> (Vec<Token>, Vec<Literal>) {
        let sm = self.unit.sm();
        let base = sm.loc(file, 0);
        let len = u32::try_from(sm.text(file).len()).unwrap_or(u32::MAX);
        let mut options = self.unit.tokens().lex_options();
        options.keep_comments = false;
        let mut lexer = Lexer::new_in_range(sm, self.unit.interner(), file, 0..len, base, options);
        lexer.set_mode(LexMode::Normal);
        let (mut out, mut literals) = (Vec::new(), Vec::new());
        loop {
            let t = lexer.next();
            match t.kind {
                TokKind::Eof => return (out, literals),
                TokKind::StringLit(_) | TokKind::RawStringLit(_) => {
                    let (Some(lo), Some(hi)) = (
                        sm.same_entry_distance(base, t.span.lo),
                        sm.same_entry_distance(base, t.span.hi),
                    ) else {
                        continue;
                    };
                    let text = sm.text(file).get(lo as usize..hi as usize).unwrap_or_default();
                    for (name, new) in [(self.rename.was, false), (self.rename.now, true)] {
                        if text.contains(name) {
                            literals.push((lo, new));
                        }
                    }
                }
                TokKind::Identifier(name) => {
                    if let (Some(new), Some(lo), Some(hi)) = (
                        self.is_new(name),
                        sm.same_entry_distance(base, t.span.lo),
                        sm.same_entry_distance(base, t.span.hi),
                    ) {
                        out.push((lo, hi, new));
                    }
                }
                _ => {}
            }
        }
    }

    /// Gives each delivered token what the two tables take it for.
    fn take(&mut self) {
        let ast = self.unit.ast();
        let delivered = &mut self.delivered;
        if delivered.is_empty() {
            return;
        }
        let mut add = |span: Span, taken: Taken| {
            if !span.lo.is_valid() || span.hi <= span.lo {
                return;
            }
            let from = delivered.partition_point(|d| d.at < span.lo);
            for d in delivered[from..].iter_mut().take_while(|d| d.at < span.hi) {
                if d.at == span.lo { d.exact.push(taken) } else { d.around.push(taken) }
            }
        };
        for (_, r) in ast.written_refs.iter() {
            add(r.range, Taken::Reference(*r));
        }
        for (d, extent) in ast.decl_extents.iter() {
            add(extent.name, Taken::Declaration(d));
        }
    }

    /// N1 and N2 of the delivered tokens.
    fn judge(&mut self) {
        for d in std::mem::take(&mut self.delivered) {
            let at = Some(d.from);
            let taken = if d.exact.is_empty() { &d.around } else { &d.exact };
            if d.new && !d.written {
                self.fail(Which::N1, "a written name is no token of the rename", true, at);
            }
            if taken.is_empty() {
                let why = "the parser received the name and no table has it";
                self.fail(Which::Records, why, d.new, at);
            }
            for &t in taken {
                self.operator |= d.new && d.written && self.is_operator(t);
                self.one_taken(t, d.new, at);
            }
        }
    }

    /// Whether the front end records the entity as an operator function, a
    /// literal operator or a conversion function.
    fn is_operator(&self, taken: Taken) -> bool {
        let named = match taken {
            Taken::Reference(r) => r.entity,
            Taken::Declaration(d) => Some(d),
        };
        named.is_some_and(|d| {
            matches!(
                self.unit.ast().decls.get(d).name().kind(),
                DeclNameKind::Operator | DeclNameKind::LiteralOperator | DeclNameKind::Conversion
            )
        })
    }

    fn one_taken(&mut self, taken: Taken, new: bool, at: Option<Loc>) {
        let ast = self.unit.ast();
        let named = match taken {
            Taken::Reference(r) => {
                if r.role == RefRole::Label {
                    self.fail(Which::Records, "a label has the name", new, at);
                    return;
                }
                // A dependent B too: the rename wrote it for what the recorded
                // instances found, and one that no record has may find another.
                // A dependent A is no use of a namespace, before the rename or
                // after it.
                if r.flags & REF_DEPENDENT != 0 || r.would_be_dependent() {
                    if new || !self.rename.namespace {
                        self.fail(Which::N2, "a dependent name", new, at);
                    }
                } else if !new && (r.entity.is_none() || r.flags & REF_UNRESOLVED != 0) {
                    let state =
                        if self.rename.namespace { FreshState::Unknown } else { FreshState::Fails };
                    self.unheld(Which::N2, state, "a name without a recorded entity", new, at);
                }
                r.entity
            }
            Taken::Declaration(d) => {
                if ast.decls.get(d).kind() == DeclKind::Label {
                    self.fail(Which::Records, "a label has the name", new, at);
                    return;
                }
                if !new && !self.rename.namespace && templated(self.unit, d) {
                    self.fail(Which::N2, "a declaration in a template", new, at);
                }
                Some(d)
            }
        };
        if let Some(e) = named.filter(|_| new) {
            if ast.language_linkage(e) == LanguageLinkage::C {
                self.fail(Which::Records, "the entity has C language linkage", new, at);
            }
            if ast.redecls_of(e).any(|d| ast.decls.cold.asm_label.get(d).is_some()) {
                self.fail(Which::Records, "the entity has an asm label", new, at);
            }
        }
    }
}

/// Whether the token read at `at` became part of the header name of an
/// inclusion or of a `__has_include`: a file's name.
fn is_header_name(pp: &PpRecord, headers: &[Span], at: Loc, fate: Fate) -> bool {
    match fate {
        Fate::Directive { .. } => within(headers, at),
        Fate::Invoked { exp } => {
            let asks = pp.def(pp.exp(exp).def).def.builtin();
            matches!(asks, Some(Builtin::HasInclude | Builtin::HasIncludeNext | Builtin::HasEmbed))
                && pp.query(exp).is_some_and(|q| within(&[q.name], at))
        }
        _ => false,
    }
}

/// Whether the preprocessor read the token as the operand of a feature test.
/// The record says which builtin consumed a token of the test's own text or of
/// an argument of the macro that has the test. Of a token that an expansion
/// put into a directive it names the expansion: it is the operand when that
/// one, or one around it, was invoked between the test's name and its `)`.
fn is_feature_operand(sm: &SourceManager, pp: &PpRecord, fate: Fate) -> bool {
    let tests = |e: ExpIx| pp.def(pp.exp(e).def).def.builtin().is_some_and(is_feature_test);
    match fate {
        Fate::Invoked { exp } => tests(exp),
        Fate::Directive { exp: Some(exp) } => std::iter::successors(Some(exp), |&e| pp.parent(e))
            .any(|e| {
                let at = pp.exp(e).name;
                pp.queries().any(|q| {
                    let test = pp.exp(q.exp);
                    tests(q.exp)
                        && sm.same_entry_distance(test.name, at).is_some()
                        && sm.same_entry_distance(at, test.end).is_some()
                })
            }),
        _ => false,
    }
}

/// Whether `asked` is a feature test: its operand is the name of an attribute,
/// a builtin, a feature, a warning, a part of the target or a module, or a word
/// that is asked whether it is a keyword. The front end answers each from its
/// own tables and looks the word up neither as an entity nor as a macro. Of the
/// others, those with a header name are [`is_header_name`]'s, `_Pragma` is a
/// directive, and the rest have no operand. No `_`, so that a new one is
/// decided here.
fn is_feature_test(asked: Builtin) -> bool {
    match asked {
        Builtin::HasFeature
        | Builtin::HasExtension
        | Builtin::HasBuiltin
        | Builtin::HasConstexprBuiltin
        | Builtin::HasAttribute
        | Builtin::HasCppAttribute
        | Builtin::HasCAttribute
        | Builtin::HasDeclspecAttribute
        | Builtin::HasWarning
        | Builtin::IsIdentifier
        | Builtin::IsTargetArch
        | Builtin::IsTargetVendor
        | Builtin::IsTargetOs
        | Builtin::IsTargetEnvironment
        | Builtin::IsTargetVariantOs
        | Builtin::IsTargetVariantEnvironment
        | Builtin::BuildingModule => true,
        Builtin::HasInclude
        | Builtin::HasIncludeNext
        | Builtin::HasEmbed
        | Builtin::Pragma
        | Builtin::Line
        | Builtin::File
        | Builtin::Date
        | Builtin::Time
        | Builtin::Counter
        | Builtin::IncludeLevel
        | Builtin::BaseFile
        | Builtin::FileName
        | Builtin::Timestamp
        | Builtin::FltEvalMethod => false,
    }
}

/// `at`, unless it is the invalid location.
fn valid(at: Loc) -> Option<Loc> {
    at.is_valid().then_some(at)
}

/// Whether `at` lies in one of `spans`, which are ascending and disjoint.
fn within(spans: &[Span], at: Loc) -> bool {
    spans[..spans.partition_point(|s| s.lo <= at)].last().is_some_and(|s| at < s.hi)
}

/// `d` is a template, a template's pattern or parameter, or inside one, by
/// its semantic or lexical context, by the declaration that holds the lambda
/// it is in, or by the front end's own mark of a dependent context (a lambda
/// in a variable template has the namespace for its context). A chain that
/// does not end within the bound counts as one.
fn templated(unit: &Unit<'_>, d: DeclId) -> bool {
    let ast = unit.ast();
    let (mut todo, mut seen) = (vec![d], Vec::new());
    while let Some(x) = todo.pop() {
        if seen.contains(&x) {
            continue;
        }
        if seen.len() >= 4096 {
            return true;
        }
        seen.push(x);
        let kind = ast.decls.get(x).kind();
        if matches!(
            kind,
            DeclKind::ClassTemplate
                | DeclKind::FunctionTemplate
                | DeclKind::VarTemplate
                | DeclKind::TypeAliasTemplate
                | DeclKind::Concept
                | DeclKind::ClassTemplatePartialSpecialization
                | DeclKind::VarTemplatePartialSpecialization
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
        ) || ast.described_template(x).is_some()
            || ast.partial_spec_info(x).is_some()
            || ast.decls.get(x).has(DeclFlags::DEPENDENT_CTX)
        {
            return true;
        }
        if matches!(kind, DeclKind::TranslationUnit | DeclKind::Namespace) {
            continue;
        }
        todo.extend(ast.decls.get(x).ctx());
        todo.extend(ast.decls.lexical_ctx(x));
        todo.extend(ast.closure_owner(x));
    }
    false
}
