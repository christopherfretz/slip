//! Probes for the openings of one macro invocation (WP-594).
use super::wp571_split::{LADDERS, WRAP, migrate};

/// A class in the first opening, its members out of line in the last one. In
/// `tail` the last opening goes on in the file. Before WP-594 `tail` ended with
/// `fold_error` (`member_outside_its_declaration`).
#[test]
fn zz_class_members_out_of_line_across_two_openings() {
    let class = "struct S { int v; int m(); static int c; };";
    let members = "int S::m() { return v; }\nint S::c = 4;";
    let user = format!(
        "namespace legacy {{ {class} }}\nint main() {{ legacy::S s{{3}}; return s.m() + legacy::S::c - 7; }}\n"
    );
    let one_line = members.replace('\n', " ");
    for (name, main, ladders) in [
        (
            "body",
            format!(
                "#define BOTH namespace legacy {{ {class} }} namespace legacy {{ {one_line} }}\nBOTH\n"
            ),
            (1, 0),
        ),
        (
            "tail",
            format!(
                "#define HEAD namespace legacy {{ {class} }} namespace legacy {{\nHEAD\n{members}\n}}\n"
            ),
            (0, 1),
        ),
    ] {
        for (mode, options, moved) in [("plain", &[][..], (0, 1)), ("ladders", LADDERS, ladders)] {
            let run = migrate(
                &format!("zz-ool-{name}-{mode}"),
                &main,
                &[("b.cpp", &user)],
                "",
                options,
                None,
            );
            let end = if moved.0 > 0 || mode == "plain" { "refusal_free" } else { "base_verified" };
            assert_eq!(run.stop(), end, "{name} {mode}: {:?}", run.summary);
            let counts = (run.side("movers").len(), run.side("stayers").len());
            assert_eq!(counts, moved, "{name} {mode}: {:?}", run.summary);
            assert_eq!(run.patch.is_empty(), moved.0 == 0, "{name} {mode}: {}", run.patch);
        }
    }
}

/// `Z` is only in the first opening. The stringized opening keeps `h(A)`, while
/// `A` and the generic `h` move, so `c` picks the generic one in the image.
#[test]
fn zz_a_kept_overload_beside_a_unit_of_one_opening() {
    for (name, linkage) in [("plain", ""), ("c", "extern \"C\" ")] {
        let main = format!(
            "{WRAP}namespace legacy {{ struct A {{ int x; }}; }}
namespace legacy {{ template <class T> int h(T) {{ return 2; }} }}
#define BOTH namespace legacy {{ struct Z {{ int q; }}; {linkage}int h(A); }} WRAP(namespace legacy {{ {linkage}int h(A) {{ return 1; }} }})
BOTH
template <class T> int c(T a) {{ return h(a); }}
int main() {{ return c(legacy::A{{1}}) - 1; }}
"
        );
        // `migrate` builds and runs the program before and after.
        let run = migrate(&format!("zz-overload-{name}"), &main, &[], "", LADDERS, None);
        assert_ne!(run.stop(), "fold_error", "{name}");
    }
}

/// The macro writes the whole definition of `J`. A plain opening of the file has
/// only an explicit instantiation. Both units moved before WP-594.
#[test]
fn zz_an_instantiation_in_a_plain_opening() {
    let main = "#define BOTH namespace legacy { template <class T> struct J { static T x; }; template <class T> T J<T>::x = 6; } namespace legacy { struct E { int e; }; }
BOTH
namespace legacy { template int J<int>::x; }
int main() { return legacy::J<int>::x - 6; }
";
    let run = migrate("zz-instantiation", main, &[], "", LADDERS, None);
    let counts = (run.side("movers").len(), run.side("stayers").len());
    assert_eq!(counts, (2, 0), "{:?}", run.summary);
}
