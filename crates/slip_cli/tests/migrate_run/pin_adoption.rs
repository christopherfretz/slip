//! Programs in which one name or one directive needs the old and the new root at
//! once, or stands in text that no edit may touch (`spec/migrate.md` §2.2 U1,
//! WP-266). The run writes only an image that every reader accepts; where it has
//! none it writes nothing and names the place (`spec/landed/migrate/WP-942.md` §2).
use super::*;

/// The only opening of `legacy` before the directive moves, and a read-only header
/// opens it again after the directive. Kept, the directive names a namespace that is
/// not declared yet. It is written for `acme`, and `stays`, which it finds no more, is
/// written in full (WP-1045).
#[test]
fn a_directive_before_a_staying_opening_names_the_new_namespace() {
    let files = [
        ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "namespace legacy { int moves() { return 1; } int other() { return 3; } }\n\
             using namespace legacy;\n#include \"dep/late.h\"\n\
             int user() { return moves() + other() + stays(); }\n",
        ),
    ];
    let written = [
        "+using namespace ::acme;\n",
        "+int user() { return ::acme::moves() + ::acme::other() + legacy::stays(); }\n",
    ];
    wp343_published("directive-before-opening", &files, &["a.cpp"], &written);
}

/// WP-266 (`KnownBitsTest.h`, qualified uses only): a directive in an unnamed
/// namespace reaches only movers, and a read-only header reopens `legacy` after it.
/// It is written for the new name alone: the part that stays is not there yet (WP-1045).
#[test]
fn a_directive_in_a_header_before_a_staying_opening_names_the_new_namespace() {
    let files = [
        (
            "h.h",
            "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
             inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
        ),
        (
            "t.h",
            "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
             inline bool f(APInt a) { return 1ul == a; }\n}\n",
        ),
        ("dep/late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"t.h\"\n#include \"dep/late.h\"\n\
             int user() { return f(legacy::APInt{1}) + legacy::stays(); }\n",
        ),
    ];
    let written = [
        "+using namespace ::acme;\n",
        "+int user() { return f(acme::APInt{1}) + legacy::stays(); }\n",
    ];
    wp343_published("header-directive-before-opening", &files, &["a.cpp"], &written);
}

/// WP-250's unparsable-reader fixture: `dep/use.h`, which no edit may touch, reads
/// the moving `remarks::moved_remark` through `main.cpp`'s directives. `remarks` stays in
/// part, so once `acme` is nominated too the name is ambiguous there.
#[test]
fn a_read_only_reader_of_a_mover_through_directives_is_refused() {
    let ro = "#pragma once\nnamespace legacy {\ntemplate <class T> struct Expected { T value; };\n\
              namespace remarks {\nstruct P { int v; };\nExpected<P> make();\n}\n}\n";
    let main = "#include \"dep/ro.h\"\n#include \"api.h\"\nusing namespace legacy;\n\
                using namespace legacy::remarks;\n#include \"dep/use.h\"\n\
                Expected<P> remarks::make() { return Expected<P>{P{3}}; }\n\
                int main() { return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }\n";
    let files = [
        ("dep/ro.h", ro),
        ("dep/use.h", "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n"),
        (
            "api.h",
            "#pragma once\nnamespace legacy {\nnamespace remarks {\n\
             inline int moved_remark() { return 4; }\n}\n}\n",
        ),
        (
            "tools.h",
            "#pragma once\nnamespace legacy {\nnamespace tools {\ninline int tool() { return 2; }\n}\n}\n",
        ),
        ("main.cpp", main),
        (
            "other.cpp",
            "#include \"api.h\"\n#include \"tools.h\"\n\
             int z() { return legacy::tools::tool() + legacy::remarks::moved_remark(); }\n",
        ),
    ];
    assert_eq!(
        wp343_refused("read-only-reader", &files, &["main.cpp", "other.cpp"]),
        ["sema_ambiguous_reference dep/use.h:2"]
    );
}

/// WP-266 review (F4): `a.cpp`'s directive comes after a read-only opening of
/// `legacy`, `t.h`'s in an unnamed namespace before any opening that stays. The first
/// stays as written and the second gets the new name alone (WP-1045).
#[test]
fn two_directives_on_both_sides_of_a_staying_opening_get_a_name_each() {
    let files = [
        (
            "h.h",
            "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
             inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
        ),
        (
            "t.h",
            "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
             inline bool f(APInt a) { return 1ul == a; }\n}\n",
        ),
        ("dep/late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"t.h\"\n#include \"dep/late.h\"\nusing namespace legacy;\n\
             int user() { return f(APInt{1}) + stays(); }\n",
        ),
    ];
    let written = [
        " using namespace legacy;\n",
        "+using namespace ::acme;\n",
        "+int user() { return f(::acme::APInt{1}) + stays(); }\n",
    ];
    wp343_published("directives-around-opening", &files, &["a.cpp"], &written);
}

/// WP-266 review (F4), WP-351's contested header target: `a.cpp` needs both sides of
/// `uses.h`'s directives, and `b.cpp`'s image declares no `legacy`: the text that is
/// right for one reader is refused by the other.
#[test]
fn a_header_directive_whose_nominee_one_reader_lacks_is_refused() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
               namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
    let files = [
        ("dep/keep.h", dep),
        (
            "own.h",
            "#pragma once\nnamespace legacy {\nint owned_fn();\nnamespace sys { int moving_sys(); }\n}\n",
        ),
        ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
        (
            "a.cpp",
            "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } \
             namespace sys { int moving_sys() { return 2; } } }\n\
             int user() { return owned_fn() + stays_sys() + moving_sys(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n",
        ),
    ];
    assert_eq!(
        wp343_refused("nominee-lacking", &files, &["a.cpp", "b.cpp"]),
        ["sema_no_member uses.h:3"]
    );
}

/// WP-266 review (F4), `moved_target`: a W1 wrap that carries `using namespace sys;`
/// into `acme` must not leave its relative target there, where it names nothing.
#[test]
fn a_moved_directive_with_a_relative_target_keeps_its_nominee() {
    let header = "namespace legacy {\nnamespace sys { int member(); }\n\
                  namespace detail { struct Unit { static const char value; }; }\n}\n\
                  namespace imported = ::legacy::sys;\n";
    let source = "#include \"dep/keep.h\"\nnamespace legacy {\nusing namespace sys;\n\
                  const char legacy::detail::Unit::value = 'z';\nint moving() { return 1; }\n}\n\
                  namespace legacy { int elsewhere() { return 2; } }\n";
    let files = [("dep/keep.h", header), ("a.cpp", source)];
    let (patch, report, _) = wp343_run_summary("moved-target", &files, &["a.cpp"]);
    let carried = "+using namespace ::legacy::sys;\n+} namespace legacy { \
                   const char legacy::detail::Unit::value = 'z'; } namespace acme {\n";
    assert!(patch.contains(carried), "{patch}");
    wp343_verified("moved-target", &report, &patch);
}

/// `e.cpp` reads the bytes of `a.h` with `#embed`: an edit of the header would change
/// `data`, so its opening is not cut and nothing is written.
#[test]
fn a_header_that_an_embed_reads_is_not_edited() {
    let h =
        "#pragma once\nnamespace legacy {\nint moves() { return 1; }\nint s() { return 2; }\n}\n";
    let files = [
        ("a.h", h),
        ("a.cpp", "#include \"a.h\"\nint main() { return legacy::moves() + legacy::s(); }\n"),
        (
            "e.cpp",
            "const unsigned char data[] = {\n#embed \"a.h\"\n};\nint main() { return data[0]; }\n",
        ),
    ];
    let root = test_root("embedded-header");
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::s()\n").unwrap();
    let options = [&ONE_PASS[..], &["--policy", policy.to_str().unwrap()]].concat();
    let (code, said) = wp343_migrate(&root, "c++20", &files, &["a.cpp", "e.cpp"], &options);
    assert_eq!(code, 0, "{said}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{said}");
    let movers = get_field(&summary, "sides").and_then(|sides| get_field(sides, "movers"));
    assert_eq!(movers, Some(&Value::Array(Vec::new())), "{said}");
    assert!(fs::read(root.join("final.patch")).unwrap_or_default().is_empty(), "{said}");
}

/// A macro of a read-only header writes `legacy::moves` twice: no edit can respell
/// it there, so the mover's reader is refused.
#[test]
fn a_read_only_macro_that_writes_a_mover_is_refused() {
    let files = [
        ("a.h", "#pragma once\nnamespace legacy { int moves(); }\n"),
        ("dep/ro.h", "#define TWO() legacy::moves() + legacy::moves()\n"),
        (
            "a.cpp",
            "#include \"a.h\"\n#include \"dep/ro.h\"\nint legacy::moves() { return 1; }\nint a() { return TWO(); }\nint main() { return a(); }\n",
        ),
    ];
    assert_eq!(
        wp343_refused("read-only-macro", &files, &["a.cpp"]),
        ["sema_undeclared_var_use dep/ro.h:1"]
    );
}

/// A root opened by a macro (WP-426's shape) whose destination is an inline
/// namespace, whose own record would change. A destination that is not inline is
/// `wp802_a_root_of_a_macro_moves_into_a_populated_destination`.
#[test]
fn a_macro_opened_root_is_not_moved_into_an_inline_destination() {
    let src = "inline namespace acme {}\n#define OPEN namespace legacy {\nOPEN\nint moves() { return 1; }\n}\n";
    assert_eq!(
        wp343_refused("inline-destination", &[("a.cpp", src)], &["a.cpp"]),
        ["Added a.cpp:1", "Removed a.cpp:1"]
    );
}
