//! Source positions read through a dependent call of a macro argument, which
//! only the judged search's new candidate writes.
use super::wp512_created::verify_report;
use super::wp571_split::migrate_values;
use super::*;

const JUDGED: &[&str] = &["--judged-control", "--from", "llvm", "--to", "mason"];
const PRE: &str = "#include <source_location>
namespace llvm { template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
";

/// A program whose compile-time value depends on a column the edit moves must
/// not be published: without the macro verify compares the value and rejects.
fn unchanged(tag: &str, text: &str) {
    let main = format!("{PRE}{text}int main() {{ return f(1); }}\n");
    let (run, [before, after]) =
        migrate_values("c++20", &format!("zz-wp603-{tag}"), &main, &[], "", JUDGED, None);
    assert_eq!(before, after, "{tag}: published with verify's consent: {}", run.patch);
}

#[test]
fn zz_wp603_builtin_column_selects_the_same_branch() {
    unchanged(
        "builtin-branch",
        "template <class T> int f(T) { if constexpr (ID(llvm::pick(T(), __builtin_COLUMN())) % 2 == 0) return 1; else return 2; }\n",
    );
}

#[test]
fn zz_wp603_builtin_column_gives_the_same_array_bound() {
    unchanged(
        "builtin-bound",
        "template <class T> int f(T) { int a[ID(llvm::pick(T(), __builtin_COLUMN()))]; return sizeof(a) / 4; }\n",
    );
}

#[test]
fn zz_wp603_source_location_selects_the_same_branch() {
    unchanged(
        "location-branch",
        "template <class T> int f(T) { if constexpr (ID(llvm::pick(T(), std::source_location::current().column())) % 2 == 0) return 1; else return 2; }\n",
    );
}

#[test]
fn zz_wp603_source_location_as_the_default_argument_of_the_moved_call() {
    unchanged(
        "location-default",
        "template <class T> int f(T) { int a[ID(llvm::here(T()))]; return sizeof(a) / 4; }\n",
    );
}

#[test]
fn zz_wp603_column_as_the_default_argument_of_another_call() {
    unchanged(
        "builtin-default",
        "template <class T> int f(T) { int a[ID(llvm::pick(T(), 1) + column(T()))]; return sizeof(a) / 4; }\n",
    );
}

#[test]
fn zz_wp603_column_written_in_the_macro_body() {
    unchanged(
        "builtin-in-body",
        "template <class T> int f(T) { int a[BODY(llvm::pick(T(), 1))]; return sizeof(a) / 4; }\n",
    );
}

/// A changed column that reaches run time may be published, but the run or
/// verify's report has to list it.
#[test]
fn zz_wp603_a_changed_column_is_listed() {
    let main = format!(
        "{PRE}template <class T> int f(T) {{ return ID(llvm::pick(T(), __builtin_COLUMN())); }}\nint main() {{ return f(1); }}\n"
    );
    let (run, [before, after]) =
        migrate_values("c++20", "zz-wp603-listed", &main, &[], "", JUDGED, None);
    let (_, doc) = verify_report(&run.root, &run.summary, "declared.decl");
    let listed = [&run.summary, &doc].iter().any(|text| format!("{text:?}").contains("column"));
    assert!(before == after || listed, "{before:?} {after:?} is listed nowhere: {}", run.patch);
}

/// Without a macro a run-time read is published with the changed value too, so
/// no fix of the macro position turns the run-time program around.
#[test]
fn zz_wp603_a_run_time_column_without_a_macro_is_published() {
    let main = format!(
        "{PRE}template <class T> int f(T) {{ return llvm::pick(T(), __builtin_COLUMN()); }}\nint main() {{ return f(1); }}\n"
    );
    let (run, [before, after]) =
        migrate_values("c++20", "zz-wp603-no-macro", &main, &[], "", JUDGED, None);
    assert_eq!((before.0 + 1, run.stop()), (after.0, "refusal_free"), "{}", run.patch);
}
