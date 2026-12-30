//! What the front end says of the names that an image refutes: a verify shard's
//! section 61, `spelling_answers` (`spec/landed/migrate/WP-985.md`). At each such
//! name it is asked which spellings reach the wanted declaration. This is its
//! answer as given, under its own words: nothing is left out or put in another
//! order, and nothing here decides anything. A declaration's id is local to one
//! parse, so none is here. Part of no digest.

use crate::edits::KeyId;

/// A closed list of words, each value under one of them.
pub trait Word: Copy + PartialEq + 'static {
    /// Every value; its place is its code in the shard.
    const ALL: &'static [Self];
    /// Its word in the JSON of a shard and of a run.
    fn word(self) -> &'static str;
}

macro_rules! words {
    ($($(#[$doc:meta])* $name:ident { $($value:ident = $word:literal,)+ })+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name { $($value,)+ }

        impl Word for $name {
            const ALL: &'static [Self] = &[$(Self::$value,)+];

            fn word(self) -> &'static str {
                match self { $(Self::$value => $word,)+ }
            }
        }
    )+};
}

words! {
    /// Why the front end was not asked about a refuted name.
    NotAsked {
        NoRow = "no_row",
        NoDeclaration = "no_declaration",
        SeveralDeclarations = "several_declarations",
        SetKey = "set_key",
    }
    /// The front end's word for a site or a declaration it gives no list for.
    RefusalWord {
        UnitNotUsable = "UnitNotUsable",
        NoSuchSite = "NoSuchSite",
        NotLeader = "NotLeader",
        MemberAccess = "MemberAccess",
        SpecialName = "SpecialName",
        NoNameWritten = "NoNameWritten",
        MacroBody = "MacroBody",
        Dependent = "Dependent",
        NotDenoted = "NotDenoted",
        UnnameableLabel = "Unnameable/Label",
        UnnameableUnnamedNamespace = "Unnameable/UnnamedNamespace",
        UnnameableHiddenFriend = "Unnameable/HiddenFriend",
        UnnameableLocal = "Unnameable/Local",
        UnnameableTemplateParameter = "Unnameable/TemplateParameter",
        UnnameableUnnamed = "Unnameable/Unnamed",
        DeclaredLater = "DeclaredLater",
        HiddenInOwnScope = "HiddenInOwnScope",
        Ambiguous = "Ambiguous",
        NoCandidate = "NoCandidate",
        UndecidedReplayDisagrees = "Undecided/ReplayDisagrees",
        UndecidedView = "Undecided/View",
        LaterClassMember = "Later/ClassMember",
        LaterUsingDecl = "Later/UsingDecl",
        LaterDeclarator = "Later/Declarator",
        LaterFriend = "Later/Friend",
        LaterMemInit = "Later/MemInit",
        LaterClosedDependentCall = "Later/ClosedDependentCall",
        LaterScopedEnumerator = "Later/ScopedEnumerator",
    }
    /// The syntactic role of the name.
    SiteRole {
        Expr = "Expr",
        Member = "Member",
        Type = "Type",
        Template = "Template",
        Nns = "Nns",
        Base = "Base",
        MemInit = "MemInit",
        UsingDecl = "UsingDecl",
        UsingDirective = "UsingDirective",
        NamespaceAlias = "NamespaceAlias",
        Elaborated = "Elaborated",
        SpecTarget = "SpecTarget",
        Concept = "Concept",
        Designator = "Designator",
        Redecl = "Redecl",
        Operator = "Operator",
        UdSuffix = "UdSuffix",
        Label = "Label",
    }
    SiteClass {
        Plain = "Plain",
        Call = "Call",
        ClosedDependentCall = "ClosedDependentCall",
        Declarator = "Declarator",
        Friend = "Friend",
    }
    /// Whether the front end's replay of the lookup gives what its parse found.
    Calibration {
        Agrees = "Agrees",
        Blocked = "Blocked",
        SkippedFoundByAdl = "Skipped/FoundByAdl",
        SkippedUnresolved = "Skipped/Unresolved",
        SkippedNoRow = "Skipped/NoRow",
    }
    Decided {
        Binds = "Binds",
        UndecidedLocalScope = "Undecided/LocalScope",
        UndecidedView = "Undecided/View",
    }
    Proved {
        Entity = "Entity",
        LookupSetOnly = "LookupSetOnly",
    }
    /// Which using-declaration it is has an id of one parse, and is not here.
    Via {
        Direct = "Direct",
        UsingDeclaration = "UsingDeclaration",
        UsingDirective = "UsingDirective",
    }
    AdlChange {
        Same = "Same",
        Ends = "Ends",
        Starts = "Starts",
    }
    SeveralScopes {
        NotComputed = "NotComputed",
    }
    Glue {
        No = "No",
        Yes = "Yes",
        NotChecked = "NotChecked",
    }
    /// Why a spelling does not reach the wanted declaration.
    Disproof {
        FoundAnotherEntity = "FoundAnotherEntity",
        FoundNothing = "FoundNothing",
        Ambiguous = "Ambiguous",
        WrongKind = "WrongKind",
    }
}

/// The answers of one reader's image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpellingAnswers {
    /// Why the image has no answers although it was to be asked; empty if it was
    /// asked. At most 4096 bytes.
    pub failed: String,
    /// Of a diagnosed image: how many spelling obligations no recorded name answers
    /// and no error is at. Whether the image refutes them is not known.
    pub unanswered: u64,
    /// One per name that the image's own parse refutes: strictly ascending by
    /// `index`. `Spellings::failed` of an `ok` shard can differ from them where
    /// the comparison of a macro's expansions decides, which runs later.
    pub names: Vec<RefutedName>,
}

/// A name that does not denote in the image what its obligation says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefutedName {
    /// The obligation's index in the overlay, as in `Spellings`. The overlay has
    /// its file, its place and the key of the wanted declaration.
    pub index: u64,
    /// As `Failed::found` and `Failed::name`. Both are empty if no name was found
    /// at the place. In a diagnosed image the key can be that of two entities.
    pub found: Option<KeyId>,
    pub name: String,
    /// The image had errors when the name was asked, so the front end's tables
    /// can have gaps.
    pub diagnosed: bool,
    pub answer: Answer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    NotAsked(NotAsked),
    Listed(SpellingList),
    Refused(Refusal),
    /// The query ended in no answer (it panicked), in at most 4096 bytes.
    Failed(String),
}

/// The spellings that the front end does not disprove, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellingList {
    pub site: SiteFacts,
    /// The range in the image from the start of the whole written name to the
    /// start of its last component, which a candidate's text replaces (WP-987).
    /// Empty for a name with nothing in front. `None` if the run did not ask for
    /// it, or if the front end records no such range in the obligation's file.
    pub written: Option<(u64, u64)>,
    /// Not empty.
    pub candidates: Vec<Candidate>,
}

/// What the front end says of the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "the front end's flags, each under its name")]
pub struct SiteFacts {
    pub role: SiteRole,
    pub class: SiteClass,
    pub calibration: Calibration,
    pub written_rooted: bool,
    pub written_components: u8,
    pub in_macro_argument: bool,
    pub selection_at_instantiation: bool,
    pub unit_has_errors: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub text: SpellingText,
    pub as_written: bool,
    pub decided: Decided,
    pub proved: Proved,
    pub via: Via,
    pub adl: AdlChange,
    pub several_scopes: SeveralScopes,
    pub glues: Glue,
}

/// A spelling: how many written components it replaces, whether it begins with
/// `::`, and the components it writes before the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellingText {
    pub replaced: u8,
    pub rooted: bool,
    pub components: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub word: RefusalWord,
    /// Of `NoCandidate`: every spelling it tried, in its order. Empty else.
    pub disproofs: Vec<(SpellingText, Disproof)>,
}
