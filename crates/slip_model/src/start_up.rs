//! The `start_up` section of a shard (`spec/landed/model/WP-674.md`): which
//! variables of static or thread storage duration one image of a unit starts,
//! and in a verify shard what the comparison of the two images left unproven
//! (`spec/landed/verify/WP-674.md`).
//!
//! Plain data. The binary and JSON forms are implemented in `formats`.

use crate::Digest;

/// How a variable gets its value. In the order of how much runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StartInit {
    Constant = 0,
    /// A compiler may give it its value before anything runs, and need not
    /// ([basic.start.static]/3).
    Early = 1,
    /// At run time, or the front end could not decide.
    Runs = 2,
}

/// One variable. The derived order is that of the lists of [`Starts`]. It is
/// no order of start-up.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StartVar {
    /// Its key as the unit has it, no rule applied. `None`: it has none.
    pub key: Option<Digest>,
    /// Its key under the declared rules: only in a verify shard, and there
    /// exactly when `key` is.
    pub mapped: Option<Digest>,
    /// For a person, and to match two variables that have no key.
    pub name: String,
    /// The front end instantiated its definition, or left it out.
    pub instantiated: bool,
    pub init: StartInit,
}

/// Why the start-up of a unit is not proven the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StartWhy {
    /// An instantiated variable and another one start in one of the images,
    /// and only the compiler knows in which order.
    OrderSensitive = 0,
    /// An instantiated variable starts in one image, and none in the other.
    OneImageOnly = 1,
    /// A variable is no longer constant. One that is outside a function may
    /// also have been absent from the pre-image.
    NoLongerConstant = 2,
}

/// What the comparison found: its reason, and how many of the verdict's
/// findings are of kind `start_up`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unproven {
    pub why: StartWhy,
    /// Not 0. The verdict's `total` counts them.
    pub findings: u64,
}

/// What one image of a unit starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Starts {
    /// The variables outside a function whose start-up is not certainly
    /// empty, ascending.
    pub starts: Vec<StartVar>,
    /// The variables of functions, ascending. Each gets its value at the
    /// first call, under a guard of its own, so none has a place in the order.
    pub locals: Vec<StartVar>,
    /// Only in a verify shard, and only when something is unproven.
    pub why: Option<Unproven>,
}

/// The section. A shard without one was written by a build that did not
/// compare start-up: it says nothing, and never "starts nothing".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartUp {
    List(Starts),
    /// The front end gave no list, and why.
    NoAnswer(String),
    /// A section of another version, whose payload this build cannot read.
    Other {
        /// Not [`StartUp::VERSION`].
        version: u64,
        payload: Vec<u8>,
    },
}

impl StartUp {
    /// The version of the layout and of the rule that says what counts as a
    /// start. Every change of either raises it.
    pub const VERSION: u64 = 1;

    /// The number of `start_up` findings of the verdict.
    pub fn findings(&self) -> u64 {
        match self {
            StartUp::List(Starts { why: Some(u), .. }) => u.findings,
            _ => 0,
        }
    }
}
