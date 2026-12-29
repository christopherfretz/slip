//! WP-724, WP-636. What the search does with a wrong image beside a refused
//! opening. With `--passes` above 1 no mover stays before the first image is
//! judged (WP-726), so the ladders still judge the image that they judged before
//! that rule: every other file names the movers of the opening in the new
//! namespace, and the image is wrong whatever it does elsewhere. The programs are
//! those of `refused_openings`, which has the ends with one pass. The engine
//! without ladders has one pass only, so the last test has a program of its own.
//!
//! No published image here is wrong. That nothing is published is a STATED LIMIT
//! and not wanted behaviour.
use super::refused_openings::{
    ALL, ASSUME, ENGINE, FIRST, FN, Files, LADDERS, LISTED, MASK, SPECIAL, STANDARDS, TIED,
    defined_apart, header, run, used,
};
use super::wp463_ladders::{report, rows};
use super::wp630_known_base::both_gcc;
use super::wp636_stays::stays;
use super::wp820_holds::states;
use super::*;

const TWO: [&str; 2] = ["--passes", "2"];
const NAMED: [&str; 2] = ["m.cpp", "int outside(const acme::Mask &m)"];

/// `a.h` cannot be cut at its stayer. The first image leaves `a.h` as it is and
/// has `names` in `file`, and `m.cpp` has an error in it. No stay from before
/// that image is reported, and the run ends with the sources.
fn refused(tag: &str, files: &Files, extra: &[&str], [file, names]: [&str; 2]) {
    let gcc = both_gcc();
    for standard in STANDARDS {
        let what = format!("{tag} {standard}");
        let ladders = run(tag, files, standard, &[LADDERS, extra, &TWO].concat(), &gcc);
        let report = report(&ladders.summary);
        assert_eq!(report.get("unwritten_openings"), Some(&Value::Null), "{what}");
        let first = &rows(report, "blame")[0];
        let image = get_str(first, "overlay").unwrap();
        assert_eq!(ladders.refused(), ["a.h"], "{what}");
        assert_eq!(ladders.text(image, "a.h"), None, "{what}");
        let text = ladders.text(image, file).unwrap();
        assert!(text.contains(names), "{what}: {text}");
        let refuted = rows(first, "refutations");
        assert!(!refuted.is_empty(), "{what}");
        for row in refuted {
            assert_eq!(get_str(row, "reason"), Some("diagnostic"), "{what}: {row:?}");
        }
        assert_eq!(ladders.stop(), "base_verified", "{what}");
        assert_eq!(ladders.published(files), [""; 0], "{what}");
    }
}

/// The table before the opening makes Kiln refuse the cut
/// (`conditional_arm_changes_scope`). `Mask` then has no definition in `acme`.
#[test]
fn limit_a_cut_refused_after_a_table_ends_the_search_with_two_passes() {
    refused("declared", &used(&[FN, MASK].concat(), true), &[], NAMED);
    refused("special", &used(&[MASK, SPECIAL].concat(), true), &[], NAMED);
    refused("friend", &used(&[TIED, FN, MASK].concat(), true), &[], NAMED);
}

/// The same table and an opening whose stayer is what a macro wrote. It lies
/// in no part of the opening that can be left out of the move.
#[test]
fn limit_a_stayer_written_by_a_macro_after_a_table_ends_the_search_with_two_passes() {
    let files = used(&[MASK, "WRAP(Fn, Ref)\n"].concat(), true);
    refused("macro", &files, &[], NAMED);
}

/// One directive in the opening writes a declaration that stays and one that
/// moves. No cut can part them, with or without the assumptions.
#[test]
fn limit_a_directive_with_a_mover_and_a_stayer_ends_the_search_with_two_passes() {
    let files = used(&[LISTED, FN, MASK].concat(), false);
    for (tag, extra) in [("directive", &[][..]), ("directive-assumed", &[ASSUME])] {
        refused(tag, &files, extra, NAMED);
    }
}

/// No declaration but a friend's names `Ghost`. It stays with the class whose
/// text writes it (WP-740), so the opening is cut after them with two passes too.
#[test]
fn a_class_that_only_a_friend_declaration_names_ends_no_search_with_two_passes() {
    let tied = TIED.replace("  friend", "  friend class Ghost;\n  friend");
    let files = used(&[&tied, FN, MASK].concat(), false);
    let gcc = both_gcc();
    for (tag, extra) in [("friend-only", &[][..]), ("friend-only-assumed", &[ASSUME])] {
        for standard in STANDARDS {
            let ladders = run(tag, &files, standard, &[LADDERS, extra, &TWO].concat(), &gcc);
            let what = format!("{tag} {standard}");
            assert_eq!(report(&ladders.summary).get("unwritten_openings"), Some(&Value::Null));
            assert_eq!(ladders.refused(), [""; 0], "{what}");
            assert_eq!(ladders.stop(), "refusal_free", "{what}");
            assert_eq!(ladders.published(&files), ALL, "{what}");
        }
    }
}

/// The opening of `m.cpp` holds no stayer and is renamed, while the class whose
/// members it defines keeps its place. No spelling defines them from there. Twin:
/// the refused opening declares `Kind` once more.
#[test]
fn limit_the_members_of_a_class_in_a_refused_opening_end_the_search_with_two_passes() {
    let names = ["m.cpp", "namespace acme {\nlegacy::Mask::Mask(int n)"];
    refused("members", &defined_apart(&[FN, MASK].concat(), true), &[], names);
    let listed = defined_apart(&[LISTED, FN, MASK].concat(), false);
    refused("members-directive", &listed, &[ASSUME], names);
    let again = defined_apart(&[FN, "enum class Kind;\n", MASK].concat(), true);
    refused("members-again", &again, &[], names);
}

/// The engine's own answer to an image that it rejects. The refusal names
/// `Mask`, so `Mask` stays before the image is judged. The rule does not reach
/// the operator: with `Mask` kept, the only opening of the operator is cut and
/// written, so the operator moves. The dependency's template then finds no `==`
/// for `Mask`. The error is in the template and names nothing that moves. `m.cpp`
/// names `size`, which stays first and cures nothing, and then all that `m.cpp`
/// reads stays (WP-934).
#[test]
fn an_image_that_the_rule_does_not_reach_is_answered_by_the_engine() {
    let equal = "inline bool operator==(const Mask &a, const Mask &b) \
                 { return a.bits == b.bits; }\n";
    let both = "#define BOTH class Fn; class Mask;\nBOTH\n";
    let mut files = header(&[both, FN, MASK, equal].concat(), false);
    let declared = "#pragma once\nnamespace legacy {\nclass Mask;\nint size(const Mask &);\n}\n";
    let main = "#include \"a.h\"\n#include \"c.h\"\n\
                int legacy::size(const Mask &m) { return m.bits; }\n\
                int main() { return legacy::same(legacy::Mask(), legacy::Mask()) + \
                2 * legacy::size(legacy::Mask()); }\n";
    files.extend([("c.h", declared.into()), ("m.cpp", main.into())]);
    let gcc = both_gcc();
    for standard in STANDARDS {
        let first = run("engine-answer", &files, standard, FIRST, &gcc);
        assert_eq!(first.stop(), "budget_exhausted", "{standard}");
        let header = first.text(first.only_image(), "a.h").unwrap();
        let moved = "} namespace acme {\ninline bool operator==(const ::legacy::Mask &a";
        assert!(header.contains(moved), "{standard}: {header}");

        let ran = run("engine-answer", &files, standard, ENGINE, &gcc);
        let kept = stays(&ran.summary);
        let equal = "legacy::operator==(const legacy::Mask &, const legacy::Mask &)";
        let want = [
            (vec!["legacy::Mask"], "opening", vec![]),
            (vec!["legacy::size(const legacy::Mask &)"], "named", vec!["m.cpp"]),
            (vec![equal], "inputs", vec!["m.cpp"]),
        ];
        assert_eq!(kept, want, "{standard}");
        assert_eq!((ran.stop(), &ran.published(&files)[..]), ("base_verified", &[][..]));
        // The first hold answers the opening whose `==` moves in plan 2 (WP-820).
        // `size` alone cures nothing, so the operator stays in plan 4 (WP-934).
        let (not, cleared) = ("not_cleared", (4, "cleared"));
        let held = [
            (2, vec![(2, not), (3, not), cleared]),
            (3, vec![(3, not), cleared]),
            (4, vec![cleared]),
        ];
        assert_eq!(states(&ran.summary), held, "{standard}");
    }
}
