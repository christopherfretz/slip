//! The transform request, kind `TRFM` (`spec/edits.md` §3), and the owned
//! set it carries (`spec/edits.md` §2.1). Work package WP-060.
//!
//! Plain data. The binary and JSON forms, and the rules a reader checks,
//! are in `formats` (`spec/landed/edits/WP-060.md`).

use crate::Digest;

/// The files Slip may edit, and which of the others the build compiles
/// from source (`spec/edits.md` §2.1; `rebuilt`, WP-118).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ownership {
    /// Canonical absolute real paths ([`is_canonical`]) of directories or
    /// files; sorted, no two equal, not empty.
    pub owned: Vec<Vec<u8>>,
    /// The same; sorted, no two equal, none also in `owned`.
    pub readonly: Vec<Vec<u8>>,
    /// The same; sorted, no two equal, none also in `owned` or in
    /// `readonly`, none `/` (WP-118). Not empty exactly in version 3 of
    /// `TRFM` and `DECL`; version 4 of `TRFM` has it either way (WP-943).
    pub rebuilt: Vec<Vec<u8>>,
}

/// The class of a file (`spec/edits.md` §2.1, WP-118): the list of the
/// longest entry covering its real path; a path no entry covers is
/// read-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileClass {
    /// May be edited; a rule may rename its entities.
    Owned,
    /// Not edited by Slip, and compiled from source in every binary that
    /// holds its names: read-only for every writer, owned for the rules
    /// (but for C language linkage, `spec/verify.md` §2.1).
    Rebuilt,
    /// Not edited; its entities keep their names.
    ReadOnly,
}

/// `entry` is a canonical absolute path (`spec/edits.md` §2.1): it starts
/// with `/`, has no empty, `.` or `..` component, no NUL byte, and has no
/// trailing `/` unless it is `/` itself.
pub fn is_canonical(entry: &[u8]) -> bool {
    if entry.contains(&0) {
        return false;
    }
    match entry.strip_prefix(b"/") {
        None => false,
        Some(b"") => true,
        Some(rest) => rest.split(|&b| b == b'/').all(|c| !matches!(c, b"" | b"." | b"..")),
    }
}

/// `path` is a canonical absolute path that can name a file
/// (`spec/edits.md` §2.1): [`is_canonical`], and not `/`.
pub fn is_file_path(path: &[u8]) -> bool {
    path != b"/" && is_canonical(path)
}

/// `entry` covers `path` (`spec/edits.md` §2.1): the entry `/` covers every
/// absolute path; any other entry covers `path` iff `path` equals it or
/// starts with it followed by `/`. `/src` covers `/src/a.cc`; `/src/a` does
/// not cover `/src/ab.cc`.
pub fn covers(entry: &[u8], path: &[u8]) -> bool {
    if entry == b"/" {
        return path.first() == Some(&b'/');
    }
    match path.strip_prefix(entry) {
        None => false,
        Some(rest) => rest.is_empty() || rest[0] == b'/',
    }
}

impl Ownership {
    /// The class of `real_path` (`spec/edits.md` §2.1, WP-118 R5.2) and,
    /// when an entry covers it, the index of the longest covering entry
    /// in its own list. The three lists share no entry, and two entries
    /// that cover one path and have one length are equal, so the longest
    /// is unique. For a value that is not valid, a tie fails closed: the
    /// first list in the order readonly, rebuilt, owned wins it (WP-118
    /// review N1), so a path is never owned by an invalid value's tie.
    pub fn class_of(&self, real_path: &[u8]) -> (FileClass, Option<usize>) {
        let longest = |list: &[Vec<u8>]| {
            let mut best: Option<(usize, usize)> = None;
            for (i, e) in list.iter().enumerate() {
                if covers(e, real_path) && best.is_none_or(|(len, _)| e.len() > len) {
                    best = Some((e.len(), i));
                }
            }
            best
        };
        let mut best: Option<(usize, FileClass, usize)> = None;
        for (list, class) in [
            (&self.readonly, FileClass::ReadOnly),
            (&self.rebuilt, FileClass::Rebuilt),
            (&self.owned, FileClass::Owned),
        ] {
            if let Some((len, i)) = longest(list)
                && best.is_none_or(|(l, ..)| len > l)
            {
                best = Some((len, class, i));
            }
        }
        match best {
            None => (FileClass::ReadOnly, None),
            Some((_, class, i)) => (class, Some(i)),
        }
    }

    /// The class of `real_path` ([`Self::class_of`]).
    pub fn class(&self, real_path: &[u8]) -> FileClass {
        self.class_of(real_path).0
    }

    /// `spec/edits.md` §2.1: some entry covers `real_path` and the longest
    /// entry covering it is in `owned`. A path no entry covers, and one
    /// whose longest covering entry is in `readonly` or in `rebuilt`, is
    /// not owned: every writer reads a rebuilt file as read-only.
    pub fn is_owned(&self, real_path: &[u8]) -> bool {
        self.class(real_path) == FileClass::Owned
    }

    /// `true` iff at least one entry in `owned`, `readonly` or `rebuilt`
    /// covers `real_path` (`spec/edits.md` §2.1, OWN-G2).
    pub fn is_listed(&self, real_path: &[u8]) -> bool {
        self.class_of(real_path).1.is_some()
    }
}

/// What the request asks for (`spec/edits.md` §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TransformKind {
    Rename = 1,
    Script = 2,
}

/// Which entities a rename's target may name (`spec/edits.md` §3, §9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetKind {
    /// Functions and variables, and their templates: what a stored request
    /// of this value has always asked for (WP-944 keeps it).
    Any = 0,
    Function = 1,
    Variable = 2,
    /// A class, struct or union that is no template (WP-944).
    Class = 3,
    /// [`TargetKind::Any`] and [`TargetKind::Class`]: what the command line
    /// asks for without `--kind`, since WP-944.
    AnyWithClass = 4,
    /// A named namespace (WP-998). Asked for by its own word alone: no other
    /// value takes in a namespace.
    Namespace = 5,
}

/// What a rename does with dependent names (`spec/edits.md` §3, §9.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dependent {
    /// Propose dependent sites where the planner has evidence (§9.4 rows 1 and
    /// 2). The default: the re-parsed post-image decides.
    #[default]
    Offer = 0,
    /// Refuse dependent names bound to subjects in instantiations
    /// (`refuse(instantiated)`), for a run whose observers are known not to be
    /// the whole program (a library's own tests).
    Refuse = 1,
    /// Leave dependent names `unresolved` (residue `dependent`, §8.4).
    Leave = 2,
}

/// A native rename (`spec/edits.md` §3, §9).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rename {
    /// The qualified name, outermost component first; at least one.
    pub target: Vec<Vec<u8>>,
    pub kind: TargetKind,
    /// An identifier, other than the last component of `target`.
    pub new_name: Vec<u8>,
    /// Since version 2 (`docs/wp/WP-139.md`).
    pub dependent: Dependent,
    /// Namespaces `new_name` must be free in besides the scopes it enters
    /// (`spec/edits.md` §9.5; WP-943): qualified names, outermost component
    /// first, each at least one component; sorted, no two equal. Not empty
    /// exactly in version 4 of `TRFM`.
    pub free_in: Vec<Vec<Vec<u8>>>,
}

/// A programmable transform (`spec/edits.md` §3, `spec/api.md` §2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Script {
    /// The `TransformId` of `spec/api.md` §2.2.
    pub id: Digest,
    /// The transform's source file, as given.
    pub file: Vec<u8>,
    /// The author's options (`spec/api.md` §2.1 rule 2), in the order given.
    pub options: Vec<Vec<u8>>,
    /// The budgets of `spec/api.md` §2.5.
    pub steps: u64,
    pub bytes: u64,
    pub depth: u64,
}

/// A transform request, kind `TRFM`, version 2, or 3 when
/// `ownership.rebuilt` is not empty (`spec/edits.md` §3, WP-118), or 4 when
/// the rename's `free_in` is not empty (WP-943), or 5 when `batch` is not
/// empty (WP-1005). Its
/// content id is the request id a map job and a map shard name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Transform {
    pub kind: TransformKind,
    pub ownership: Ownership,
    /// Every edit of the run is one atomic group (`spec/edits.md` §5.5);
    /// true for a rename.
    pub indivisible: bool,
    /// Present iff `kind` is `Rename` and `batch` is empty.
    pub rename: Option<Rename>,
    /// The renames of a request for several, in the order given: none, or
    /// two or more (`spec/landed/edits/WP-1005.md`; one is `rename`). No two
    /// have one target or one new name, and no new name is the last
    /// component of a target.
    pub batch: Vec<Rename>,
    /// Present iff `kind` is `Script`.
    pub script: Option<Script>,
}

impl Transform {
    /// The request of each rename alone, in order, with this one's ownership:
    /// this request itself for one rename, none for a script.
    pub fn lines(&self) -> Vec<Transform> {
        if self.batch.is_empty() {
            return if self.rename.is_some() { vec![self.clone()] } else { Vec::new() };
        }
        self.batch
            .iter()
            .map(|r| Transform { rename: Some(r.clone()), batch: Vec::new(), ..self.clone() })
            .collect()
    }
}

/// Two renames of one request that no request may have together, by their
/// indices (`spec/landed/edits/WP-1005.md` §2). The second is the one that
/// breaks the rule; the first may come after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchClash {
    /// Both have one target.
    Target(usize, usize),
    /// Both have one new name, in whatever scopes.
    NewName(usize, usize),
    /// The new name of the second is the last component of the first's
    /// target.
    Chain(usize, usize),
}

/// The first clash of `batch`, by the later of its two renames.
pub fn batch_clash(batch: &[Rename]) -> Option<BatchClash> {
    for (j, b) in batch.iter().enumerate() {
        for (i, a) in batch[..j].iter().enumerate() {
            if a.target == b.target {
                return Some(BatchClash::Target(i, j));
            }
            if a.new_name == b.new_name {
                return Some(BatchClash::NewName(i, j));
            }
            if a.target.last() == Some(&b.new_name) {
                return Some(BatchClash::Chain(i, j));
            }
            if b.target.last() == Some(&a.new_name) {
                return Some(BatchClash::Chain(j, i));
            }
        }
    }
    None
}

/// Every keyword of C++98 to C++26, and the alternative representations,
/// which are reserved as keywords are ([lex.key]/2): no component of a
/// rename's target and no new name may be one (`spec/edits.md` §3).
/// Identifiers with special meaning (`final`, `override`, `import`,
/// `module`, [lex.name] Table 4) are not keywords and are allowed.
/// C++98 has 63, C++11 adds 10, C++20 8, C++26 1; with the 11 alternative
/// representations, 93.
pub(crate) const KEYWORDS: [&str; 93] = [
    // [lex.key] Table 5, C++98 (ISO/IEC 14882:1998 2.11 Table 3).
    "asm",
    "auto",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "const_cast",
    "continue",
    "default",
    "delete",
    "do",
    "double",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "float",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "operator",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
    "while",
    // [lex.key] Table 5, added by C++11 (ISO/IEC 14882:2011 2.12 Table 4).
    "alignas",
    "alignof",
    "char16_t",
    "char32_t",
    "constexpr",
    "decltype",
    "noexcept",
    "nullptr",
    "static_assert",
    "thread_local",
    // [lex.key] Table 5, added by C++20 (ISO/IEC 14882:2020 5.11 Table 5).
    "char8_t",
    "co_await",
    "co_return",
    "co_yield",
    "concept",
    "consteval",
    "constinit",
    "requires",
    // [lex.key] Table 5, added by C++26 (P2900, contracts).
    "contract_assert",
    // [lex.key]/2 Table 6 ([lex.digraph]): the alternative representations,
    // reserved since C++98.
    "and",
    "and_eq",
    "bitand",
    "bitor",
    "compl",
    "not",
    "not_eq",
    "or",
    "or_eq",
    "xor",
    "xor_eq",
];

/// `name` is one of [`KEYWORDS`].
pub(crate) fn is_keyword(name: &[u8]) -> bool {
    KEYWORDS.iter().any(|k| k.as_bytes() == name)
}

/// `name` is one plain identifier (`spec/api.md` §6.1 rule 1): it matches
/// `[A-Za-z_][A-Za-z0-9_]*` and is not one of [`KEYWORDS`].
pub(crate) fn is_plain(name: &[u8]) -> bool {
    is_identifier(name) && !is_keyword(name)
}

/// `name` matches `[A-Za-z_][A-Za-z0-9_]*` (`spec/edits.md` §3).
pub(crate) fn is_identifier(name: &[u8]) -> bool {
    match name.split_first() {
        None => false,
        Some((first, rest)) => {
            (first.is_ascii_alphabetic() || *first == b'_')
                && rest.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        }
    }
}
