//! The Slip/Kiln boundary (`docs/design/05-kiln-interface.md`).
//!
//! This is the only Slip crate that links Kiln. It drives Kiln's front end
//! over a normalised compile command and turns what Kiln produced into
//! Slip's own model types (`slip_model`).
//!
//! **No Kiln type outside [`kiln`], [`Unit`]'s methods, [`inclusions`],
//! [`openings`], [`ranges`], [`readings`], [`sites`], [`snippet`],
//! [`spelling_query`], [`unit_symbols`] and [`written`].**
//! The public interface is:
//!
//! - the parse task (`spec/model.md` §8.4): [`parse_observer`] (an
//!   observer to its shard, through Kiln's front-end library entry
//!   `kiln_driver::front_end::run_front_end`) and [`parse_observer_with`]
//!   (the same, with a closure called on the finished [`Unit`] before
//!   anything is dropped: the production entry of the semantic digest),
//!   whose [`ParseOptions`] ask for what the front end keeps only on
//!   request (the preprocessing record, the written-reference and
//!   declaration-extent tables);
//! - [`KilnCheck`] (`spec/cdb.md` §6) and [`kiln_version`];
//! - the module [`session`]: the transform unit compiled once and run
//!   many times (`spec/api.md` §2), whose types name no Kiln type;
//! - the module [`kiln`] (re-exports of Kiln's crates), which [`Unit`]'s
//!   methods name, the module [`ranges`] (the file range of a token span
//!   and its tier, and unit order: `spec/api.md` §1 and §5.4, over Kiln's
//!   locations) and the module [`snippet`] (an in-memory front end for
//!   tests, whose types name Kiln's);
//! - the module [`written`]: a unit's names as written, from Kiln's
//!   written-reference and declaration-extent tables (`spec/edits.md`
//!   §9.7), whose types name Kiln's spans and declarations;
//! - the module [`openings`]: a namespace opening as Kiln's records tell
//!   it (whether it is plain, written `inline`, macro names, where a paste
//!   is admissible), failing closed where no record answers (WP-193
//!   package K1, WP-298);
//! - the module [`readings`]: each reading (inclusion instance) of each
//!   file of a unit, its skipped groups and the instance of a location, from
//!   Kiln's preprocessing record, failing closed to opaque (WP-193 package
//!   K2);
//! - the module [`unit_symbols`]: the symbols that a named compiler gives a
//!   unit's declarations and types, from Kiln's list, whose types name
//!   Kiln's declarations and types (WP-851);
//! - the module [`spelling_query`]: which spellings of a written name reach a
//!   declaration, as the front end answers it, in the words of a shard
//!   (WP-985);
//! - the module [`fresh_name`]: what the records of a unit say of the two
//!   names of a rename (`spec/landed/verify/WP-948.md`), whose types name no
//!   Kiln type;
//! - the module [`sites`]: where a name token is written and why it
//!   cannot be edited (`spec/edits.md` §2.2, §2.3), over Kiln's spans and
//!   buffer ids; the module [`scan`]: the lexical half of the residue scan
//!   (§8.4), Kiln's lexer over bytes, whose types name no Kiln type; the
//!   module [`tree`]: a front end over files written to a fresh directory
//!   (and `tree::run_kiln`, Kiln's driver for a module image),
//!   for tests.
//!
//! So a Kiln API change touches this crate and the crates that may name
//! those modules, and no other. Outside this crate only `slip_digest` and
//! `slip_script` may name them (and so call [`Unit`]'s methods; any crate
//! may pass a `&Unit` on), and `snippet` also the tests of the crates that
//! link Kiln (`spec/harness.md` §3 `kiln-boundary`,
//! `spec/landed/harness/WP-021.md`).

#![forbid(unsafe_code)]

#[cfg(test)]
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

mod check;
pub mod fresh_name;
pub mod inclusions;
pub mod linkage_deps;
pub mod linker_strings;
mod lookups;
mod main_file;
mod parse;
#[cfg(test)]
mod zz_review_850;
pub mod ranges;

/// Kiln's own crates, for the Slip crates whose subject is Kiln's AST.
///
/// The semantic digest is specified field by field against Kiln's AST
/// (`spec/digest-kinds.md`), so `slip_digest` has to name Kiln's types; it
/// names them through here, and this crate's manifest stays the only one
/// that names a `kiln_*` crate (`spec/harness.md` §3, `kiln-boundary`).
/// Only `slip_digest` and `slip_script` may use this module. `oven` is
/// there for [`snippet::Parsed::oven`] and [`Unit::oven`]; `pp` for the
/// preprocessing record ([`Unit::pp_record`], Kiln's `kiln_pp::PpRecord`)
/// and `lex` for `kiln_lex::token_end` (the end of a token), so that the
/// packages reading them call Kiln's functions and take no Kiln
/// dependency of their own (`docs/wp/WP-101.md`).
pub mod kiln {
    pub use kiln_abi as abi;
    pub use kiln_ast as ast;
    pub use kiln_lex as lex;
    pub use kiln_oven as oven;
    pub use kiln_parse as parse;
    pub use kiln_pp as pp;
    pub use kiln_snap as snap;
    pub use kiln_source as source;

    pub mod definition_lookup {
        pub use kiln_driver::{
            DeclIdentityMove, DeclIdentityMoveError, DefinitionCandidate, DefinitionCandidates,
            DestinationCollisionKind, MergedEntity, NamespaceRename, definition_candidate_row,
            definition_candidates, definition_candidates_after_move,
        };
    }

    /// Kiln's using-directive witnesses (Kiln `spec/ast.md` §18.16.7, WP-255).
    pub mod directive_witnesses {
        pub use kiln_driver::{
            DirectiveWitness, DirectiveWitnessGap, DirectiveWitnessUnknown, MovedDeclarations,
            UsingDirectiveWitnessIndex, UsingDirectiveWitnesses,
        };
    }

    /// The digest of what a unit resolved to, taken by
    /// [`Unit::outcome`](crate::Unit::outcome), and its comparison (WP-953).
    pub mod outcome {
        pub use kiln_driver::outcome::*;
    }

    /// Which spellings reach a declaration at a written name, asked through
    /// [`Unit::spelling_query`](crate::Unit::spelling_query) (WP-985).
    pub mod spelling {
        pub use kiln_driver::spelling::*;
    }

    /// What a written qualified name holds between its components (Kiln
    /// `spec/ast.md` "Between the components of a written name"), asked
    /// through [`Unit::name_gaps`](crate::Unit::name_gaps).
    pub mod name_gaps {
        pub use kiln_driver::{NameGap, NameGapError, NameGapInfo};
    }

    pub mod requal {
        pub use kiln_driver::{
            AddedUsingDirective, BoundarySide, LandingReason, MemberDeclaratorForm,
            OpeningWrapSegment, RequalReason, RequalSession, SplitSegmentRefusal, SplitSide,
            StringizedKind, UnchangedDeclarator, UnplacedMember, placement_certificate,
            projected_respell_target, respell_admissible, respell_admissible_projected,
            respell_member_declarator_admissible, respell_member_declarator_in_place,
            respell_namespace_declarator_admissible, respell_out_of_line_in_place,
            respell_stringized_argument_admissible, stringized_literal_holders,
        };
    }
}

pub mod directive_witnesses;
pub mod observed_arms;
pub mod openings;
pub mod placement_checks;
pub mod spelling_query;
pub use parse::{PlacementDiscovery, PlacementPolicy, diagnostics, preprocess};
pub mod readings;
pub mod scan;
pub mod session;
pub mod sites;
pub mod snippet;
pub mod toolchain;
pub mod tree;
pub mod uncovered;
pub mod unit_symbols;
pub mod whole_sets;
pub mod written;
mod written_assoc;
mod written_ops;

pub use check::{KilnCheck, clang_level, cxx20_or_later, kiln_switch_in_environment};
pub use lookups::Lookups;
pub use parse::{
    EffectiveRecording, ParseOptions, Tokens, Unit, observer_frontend_runs, parse_observer,
    parse_observer_with, parse_with_diagnostics, parse_with_migration_diagnostics, switch_message,
    with_verify_snapshot,
};
pub use toolchain::{
    CompilerDoubt, CxxLibrary, GccInstallInfo, HostToolchain, PROBE_FLAG_SETS, SearchProbe,
    cxx_library, host_toolchain,
};

/// The 9-hex-digit commit pin of the `kiln` submodule this build of Slip
/// links (`SLIP_KILN_PIN`, validated and set by `build.rs`, which fails the
/// build closed if neither `SLIP_KILN_PIN` nor the `kiln` submodule git
/// metadata supplies a pin).
pub fn kiln_pin() -> &'static str {
    env!("SLIP_KILN_PIN")
}

/// The identity of the Kiln front end this build of Slip links:
/// `MAJOR.MINOR.PATCH[-PRE]+<9-hex-pin>` (e.g. `1.4.0+76435783a`).
///
/// Including the pinned commit ensures that moving the `kiln` submodule
/// changes the plan's identity (`Plan.tool_kiln`) and lets Slip refuse plans
/// and map runs created at another Kiln pin even when Kiln's semver does not
/// change. An unpinned spelling cannot be produced.
pub fn kiln_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| format!("{}+{}", kiln_driver::version::VERSION, kiln_pin())).as_str()
}

#[cfg(test)]
mod tests {
    #[test]
    fn links_kiln() {
        let v = super::kiln_version();
        assert!(v.split('.').count() >= 3, "unexpected Kiln version {v:?}");
        let pin = super::kiln_pin();
        assert_eq!(pin.len(), 9, "expected 9-hex Kiln pin, got {pin:?}");
        assert!(
            pin.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "expected lowercase hex Kiln pin, got {pin:?}"
        );
        assert_eq!(v, format!("{}+{pin}", kiln_driver::version::VERSION));
    }
}
