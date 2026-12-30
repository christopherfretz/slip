//! What the front end's outcome digests say of a reader: a verify shard's
//! section 59, `outcome_digest` (`spec/model.md` §8.16, WP-953). The front end
//! digests what each entity of the unit resolved to, in the source under the
//! move's name map and in the image under none, and compares the two. This is
//! its answer, not a reading of it. Part of no digest.

/// At most this many rows are listed, but for a unit of which
/// [`OutcomeDigest::lists_all`] says that all are; the counts have all.
pub const LISTED_MAX: usize = 50;

/// What the reason of a unit has before the front end's verdict on the order in which
/// the unit starts its variables.
pub const INIT_ORDER: &str = "init_order: ";
/// What stands before a reason of the front end: the side that it is of.
pub const SIDES: [&str; 2] = ["source: ", "image: "];

/// The front end's comparison of the two outcomes of one reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeDigest {
    pub unit: UnitVerdict,
    /// What the unit has against it beside its rows, at most 4096 bytes: why it
    /// has no rows, or what is not equal although no live row says so. Empty for
    /// `Equal`.
    pub reason: String,
    /// The pairs of rows with something that lives in the unit, by verdict.
    pub live: RowCounts,
    /// The other ones. They decide nothing.
    pub not_live: RowCounts,
    /// Why live rows are unknown, each with its number of rows: strictly
    /// ascending by the words, at most 4096 bytes each.
    pub reasons: Vec<(String, u64)>,
    /// Live pairs that are not equal: first those with a known difference, then the
    /// others, both in the front end's order. `live` says how many there are. At
    /// most [`LISTED_MAX`], or all if each differs in nothing but a string made
    /// from a name.
    pub rows: Vec<OutcomeRow>,
}

impl OutcomeDigest {
    /// Whether the unit is equal in core and `rows` are all of its live pairs that
    /// are not equal, each with no other difference than a string made from a name
    /// (WP-963). Its list has no end, since a report names each of them.
    pub fn lists_all(&self) -> bool {
        self.unit == UnitVerdict::EqualInCore
            && self.live.unequal() == Some(self.rows.len() as u64)
            && self.rows.iter().all(OutcomeRow::is_name_text)
    }

    /// Whether the unit is unknown and nothing that the front end does say is against
    /// it: no live row is known to differ, not even in a text alone, and neither is the
    /// order in which the unit starts its variables (WP-984).
    pub fn says_nothing_against(&self) -> bool {
        let RowCounts { equal: _, equal_in_core, different, unknown: _, added, removed } =
            self.live;
        // An order that is not known has the side that it is not known of.
        let known = |(at, _): (usize, &str)| {
            let words = &self.reason[at + INIT_ORDER.len()..];
            !SIDES.iter().any(|side| words.starts_with(side))
        };
        self.unit == UnitVerdict::Unknown
            && [equal_in_core, different, added, removed] == [0; 4]
            && !self.reason.match_indices(INIT_ORDER).any(known)
            // One that was cut may have lost it.
            && self.reason.len() + 4 <= crate::formats::MESSAGE_MAX
    }

    /// Of a reader that has no comparison, for the reason `why`.
    pub fn unknown(why: &str) -> Self {
        Self {
            unit: UnitVerdict::Unknown,
            reason: crate::formats::clip_message(why).to_owned(),
            live: RowCounts::default(),
            not_live: RowCounts::default(),
            reasons: Vec::new(),
            rows: Vec::new(),
        }
    }
}

/// The verdict on a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitVerdict {
    Equal = 0,
    EqualInCore = 1,
    Different = 2,
    Unknown = 3,
}

impl UnitVerdict {
    pub const ALL: [Self; 4] = [Self::Equal, Self::EqualInCore, Self::Different, Self::Unknown];

    /// Its name in the JSON of a run.
    pub fn name(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::EqualInCore => "equal_in_core",
            Self::Different => "different",
            Self::Unknown => "unknown",
        }
    }
}

/// The verdict on a pair of rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowVerdict {
    Equal = 0,
    EqualInCore = 1,
    Different = 2,
    Unknown = 3,
    /// Only the image has the row.
    Added = 4,
    /// Only the source has it.
    Removed = 5,
}

/// The kind of a row, as the front end names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKind {
    Function = 1,
    Variable = 2,
    MemberInitializer = 3,
    Class = 4,
    Enumeration = 5,
    Declared = 6,
}

/// A number of pairs by verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowCounts {
    pub equal: u64,
    pub equal_in_core: u64,
    pub different: u64,
    pub unknown: u64,
    pub added: u64,
    pub removed: u64,
}

impl RowCounts {
    /// Counts one pair.
    pub fn add(&mut self, verdict: RowVerdict) {
        let n = match verdict {
            RowVerdict::Equal => &mut self.equal,
            RowVerdict::EqualInCore => &mut self.equal_in_core,
            RowVerdict::Different => &mut self.different,
            RowVerdict::Unknown => &mut self.unknown,
            RowVerdict::Added => &mut self.added,
            RowVerdict::Removed => &mut self.removed,
        };
        *n = n.saturating_add(1);
    }

    /// The pairs that are not equal; `None` if no `u64` holds their number.
    pub fn unequal(&self) -> Option<u64> {
        let Self { equal: _, equal_in_core, different, unknown, added, removed } = *self;
        [equal_in_core, different, unknown, added, removed]
            .into_iter()
            .try_fold(0u64, u64::checked_add)
    }
}

/// The components beside the core in which two digests differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Components {
    /// Values at source-position sites.
    pub position: bool,
    /// Strings made from names.
    pub name_text: bool,
    /// Strings made from written tokens.
    pub spelled_text: bool,
}

impl Components {
    /// Strings made from names, and nothing else.
    pub const NAME_TEXT: Self = Self { position: false, name_text: true, spelled_text: false };

    pub fn any(self) -> bool {
        self.position || self.name_text || self.spelled_text
    }

    /// The names of those that differ.
    pub fn names(self) -> Vec<&'static str> {
        let all = [
            (self.position, "position"),
            (self.name_text, "name_text"),
            (self.spelled_text, "spelled_text"),
        ];
        all.into_iter().filter(|(differs, _)| *differs).map(|(_, name)| name).collect()
    }
}

/// One live pair that is not equal. Its name and its place are the source's,
/// and the image's for one that only the image has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeRow {
    pub kind: RowKind,
    pub verdict: RowVerdict,
    /// Set exactly for `EqualInCore`.
    pub components: Components,
    /// The front end's words, at most 4096 bytes: for `Unknown`, and empty for
    /// every other verdict.
    pub reason: String,
    /// The entity's qualified name, at most 4096 bytes.
    pub name: String,
    /// The file of its first declaration and the offset there. Empty and 0 for
    /// one that no file declares.
    pub file: Vec<u8>,
    pub offset: u64,
    /// The front end's key of the row; `None` for an entity that it cannot key.
    pub key: Option<u128>,
}

impl OutcomeRow {
    /// Nothing differs but a string that the compiler makes from a name.
    pub fn is_name_text(&self) -> bool {
        self.verdict == RowVerdict::EqualInCore && self.components == Components::NAME_TEXT
    }
}
