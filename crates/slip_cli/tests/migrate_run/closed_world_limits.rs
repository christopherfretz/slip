//! Right images that no run publishes by the records alone (`--records-only`), as only
//! undecided rows that are equal in both images speak against them (the
//! `*_limit_*` tests of `wp569_limits.rs`, `wp584_control.rs`,
//! `wp584_operators.rs` and `wp584_readers.rs`). Here the same programs run with the comparison
//! of the compiled code (`spec/landed/migrate/WP-794.md`), each beside a program whose image is wrong.

use super::emitted_images::{Compiler, Ran, clang, gccs};
use super::equal_undecided::{
    CAN, Case, ENGINE, LADDERS, OTHER, decided_in, dep, left_open, moved, value,
};
use super::one_pass::ONE_PASS;
use super::wp463_ladders::rows;
use super::wp569_limits::{DEP, LAMBDA, NOT_REACHED, header_with, instantiation};
use super::wp584_compilers::movers;
use super::wp584_control::{SYS, bound_by_operator};
use super::wp584_operators::print_conversion;
use super::wp584_readers::{
    APART, DESTROYS_INT, LAMBDA_ASSERT, LAMBDA_ENUM, LAMBDA_INSTANTIATION, MOVES, USES,
};
use super::wp636_stays::{causes, first_rejection};
use super::*;

const STANDARD: &str = "c++23";
const MODES: [&str; 2] = [ENGINE, LADDERS];

/// Clang, and GCC 14 and 13.
fn compilers() -> Vec<Compiler> {
    let mut all = gccs("undecided rows in the closed world");
    all.push(clang());
    all
}

fn compared(case: &Case, compiler: &Compiler, mode: &str) -> Ran {
    case.run(compiler, STANDARD, &[mode])
}

/// The comparison accepts `reader`, `count` names move, and the program
/// returns 7 before and after with the compiler of the database.
fn published(ran: &Ran, compiler: &Compiler, reader: &str, count: u64) -> PathBuf {
    let [_, image] = moved(ran, compiler, STANDARD, [7, 7]);
    decided_in(ran, reader);
    assert_eq!(movers(&ran.summary), Some(count), "{}", ran.at);
    image
}

/// The constant that a lambda without a class of its own asks for: 7, and 50
/// after the move with GCC (`dep` of `equal_undecided.rs`).
const ASK: &str = "([] { return can<decltype(t), legacy::E, L>(L{}, 0); }())";

/// `rest` after a header `dep/dep.h`, in which GCC finds another constant for
/// [`ASK`] after the move. The second constant has another type too.
fn asks(rest: &str) -> String {
    let can = CAN.replace("MOVED", "").replace("FIRST", "7").replace("SECOND", "50");
    let one = "constexpr int can(L, long)";
    assert!(can.contains(one));
    let can = can.replace(one, "constexpr long long can(L, long)");
    format!("{can}struct L {{ }};\n{}", rest.replace("ASK", ASK))
}

/// What a program built by GCC does whose image a Clang database lets through.
enum ByGcc {
    Returns(i32),
    /// The image does not build, for a `static_assert`.
    Asserts,
}

/// A database that names GCC refuses the image, and nothing moves. One that
/// names Clang publishes it, 7 before and after. The database's compiler
/// decides; a product built by another compiler than the database names is
/// which is none of its builds (`wp584_limit_two_compilers_that_disagree_*`).
fn wrong_with_gcc(case: &Case, reader: &str, by_gcc: &ByGcc) {
    let gccs = gccs("a wrong image in the closed world");
    for mode in MODES {
        for gcc in &gccs {
            let ran = compared(case, gcc, mode);
            let why = match by_gcc {
                ByGcc::Returns(_) => OTHER,
                ByGcc::Asserts => "error: static assertion failed",
            };
            left_open(&ran, why);
            assert_eq!(movers(&ran.summary), Some(0), "{}", ran.at);
            let stop = if mode == ENGINE { "base_verified" } else { "reader_not_accepted" };
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some(stop), "{}", ran.at);
            assert_eq!(value(gcc, STANDARD, &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
        }
        let ran = compared(case, &clang(), mode);
        let image = published(&ran, &clang(), reader, 2);
        for gcc in &gccs {
            if let ByGcc::Returns(code) = by_gcc {
                assert_eq!(value(gcc, STANDARD, &image, "-O0"), *code, "{}", ran.at);
                continue;
            }
            let mut build = (gcc.build)();
            build.arg(format!("-std={STANDARD}")).arg("-fsyntax-only");
            let out = build.arg(image.join(&reader[1..])).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && said.contains("static assertion failed"), "{said}");
        }
    }
}

/// The program of `wp584_limit_a_right_image_that_verify_cannot_decide_is_not_published`,
/// and of `wp584_a_changed_answer_that_verify_cannot_decide_is_not_published`,
/// which is wrong with every compiler.
#[test]
fn wp794_an_array_of_variable_bound_is_decided_by_the_comparison() {
    let _back_out = back_out::back_out();
    let case = |tag: &str, hidden: &str| {
        let (header, main) = bound_by_operator(hidden);
        Case::new(tag, &[("a.h", header), ("m.cpp", &main)])
    };
    let [right, wrong] = [case("bound", ""), case("bound-hidden", "namespace msys { }")];
    for compiler in compilers() {
        for mode in MODES {
            let options = [&[mode], &SYS[..]].concat();
            let ran = right.run(&compiler, STANDARD, &options);
            published(&ran, &compiler, "/m.cpp", 2);

            let ran = wrong.run(&compiler, STANDARD, &options);
            assert_eq!(ran.patch, "", "{}", ran.at);
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("base_verified"), "{}", ran.at);
            assert_eq!(movers(&ran.summary), Some(0), "{}", ran.at);
            // The ladders end with no edit and name no reader.
            if mode == ENGINE {
                let stay = "finding: Removed: all that m.cpp reads: \
                            legacy::sys::f(); legacy::sys::operator+(U, U)";
                assert_eq!(causes(&ran.root, &ran.summary), [stay], "{}", ran.at);
            }
        }
    }
}

/// `lambda-assert` and `lambda-enum` of
/// `wp584_limit_a_lambda_in_an_edited_file_withholds_the_run`. In the wrong
/// programs the same line asks for a constant that changes with GCC: the
/// assertion fails after the move, and the enumeration gets another size.
#[test]
fn wp794_a_lambda_at_namespace_scope_is_decided_by_the_comparison() {
    let _back_out = back_out::back_out();
    for (tag, line) in [("assert", LAMBDA_ASSERT), ("enum", LAMBDA_ENUM)] {
        let case = Case::new(tag, &[("b.cpp", &format!("{line}{USES}")), ("m.cpp", MOVES)]);
        for compiler in compilers() {
            for mode in MODES {
                published(&compared(&case, &compiler, mode), &compiler, "/b.cpp", 1);
            }
        }
    }
    let sized = USES.replace("- 7", "- 7 + (sizeof(F) == 4 ? 0 : 43)");
    let sized = format!("enum F : decltype(ASK) {{ e }};\n{sized}");
    let asserted = format!("static_assert(ASK == 7);\n{USES}");
    let wrong =
        [("assert-asks", asserted, ByGcc::Asserts), ("enum-asks", sized, ByGcc::Returns(50))];
    for (tag, b, by_gcc) in wrong {
        let files = [("dep/dep.h", &*dep("k")), ("b.cpp", &*asks(&b)), ("m.cpp", MOVES)];
        wrong_with_gcc(&Case::new(tag, &files), "/b.cpp", &by_gcc);
    }
}

/// `lost-read` of `wp584_limit_a_right_image_with_a_pseudo_destructor_is_not_published`, whose
/// qualifier no record has.
/// In the wrong program the same file has an array whose bound changes with GCC.
#[test]
fn wp794_a_read_pseudo_destructor_is_decided_by_the_comparison() {
    let _back_out = back_out::back_out();
    let library =
        format!("#pragma once\nnamespace legacy {{ struct B {{ int d = 9; }}; }}\n{DESTROYS_INT}");
    let main = format!("#include \"dep/dep.h\"\n{APART}");
    let case = Case::new("destroys", &[("dep/dep.h", &library), ("m.cpp", &main)]);
    for compiler in compilers() {
        for mode in MODES {
            published(&compared(&case, &compiler, mode), &compiler, "/m.cpp", 1);
        }
    }
    let main = APART
        .replace("+ 7;", "+ sizeof a;")
        .replace("{ return legacy", "{ char a[ASK]; return legacy");
    assert!(main.contains("ASK") && main.contains("sizeof a"));
    let library = format!("{}{DESTROYS_INT}", dep("k"));
    let case = Case::new("destroys-asks", &[("dep/dep.h", &library), ("m.cpp", &asks(&main))]);
    wrong_with_gcc(&case, "/m.cpp", &ByGcc::Returns(50));
}

/// The program of `wp584_limit_a_substitution_in_the_standard_library_is_undecided`.
fn prints() -> Case {
    let [unit, main] = print_conversion();
    Case::new("prints", &[("u00.cpp", &unit), ("m.cpp", &main)])
}

/// The program of [`prints`] that also asks a trait of the standard library
/// whether a generic lambda can be called. The lambda calls `k`, of which the
/// new namespace has one that GCC takes for a second candidate: then the call
/// is ambiguous and the answer is no. Clang says yes before and after. The
/// trait's substitution is a row that is equal in both images, as all others.
fn prints_and_asks() -> Case {
    let [unit, main] = print_conversion();
    let (class, end) = ("struct Arg00 {", "== \"v1\"; }(); }");
    assert!(unit.contains(class) && unit.contains(end));
    let unit = unit
        .replace(class, "struct Arg00 : ::B {")
        .replace(end, "== \"v1\"; }() && std::is_invocable_v<decltype((t)), const Arg00 &>; }");
    let unit = format!(
        "#include <type_traits>
#include \"dep/dep.h\"
constexpr auto t = [](auto x) -> decltype(k({{}}, x), char()) {{ return 0; }};
{unit}"
    );
    Case::new("prints-asks", &[("dep/dep.h", &dep("k")), ("u00.cpp", &unit), ("m.cpp", &main)])
}

/// GCC 14. No GCC 13 here: where GCC 14 is installed too, the front end reads
/// its library, and a compiler that reads another one decides nothing
/// (`library mismatch`, `spec/landed/migrate/WP-713.md` §7).
fn newer_gcc() -> Option<Compiler> {
    let gccs = gccs("the standard library in the closed world");
    gccs.into_iter().find(|gcc| gcc.name == "gcc-14")
}

/// The right program is published. With GCC the image of [`prints_and_asks`]
/// is wrong, and the comparison is what refuses it.
#[test]
fn wp794_a_substitution_in_the_standard_library_is_decided_by_the_comparison() {
    let _back_out = back_out::back_out();
    let [right, wrong] = [prints(), prints_and_asks()];
    for mode in MODES {
        for compiler in [clang()].into_iter().chain(newer_gcc()) {
            published(&compared(&right, &compiler, mode), &compiler, "/u00.cpp", 3);
        }
        let Some(gcc) = newer_gcc() else { continue };
        let ran = compared(&wrong, &gcc, mode);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(movers(&ran.summary), Some(0), "{}", ran.at);
        assert_eq!(value(&gcc, STANDARD, &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
        if mode == ENGINE {
            // The search goes on after that refusal and finds nothing to publish.
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("base_verified"), "{}", ran.at);
            let first = first_rejection(&ran.summary);
            let [reader] = &first[..] else { panic!("{}: {first:?}", ran.at) };
            assert!(reader.starts_with(&format!("u00.cpp: unverified: {OTHER}")), "{reader}");
            // The test of what the constant answered.
            let gone =
                if cfg!(target_arch = "aarch64") { "and w0, w0, 255" } else { "testb %al, %al" };
            assert!(reader.contains(&format!("`{gone}` is gone")), "{reader}");
        } else {
            left_open(&ran, OTHER);
            let stop = Some("reader_not_accepted");
            assert_eq!(get_str(&ran.summary, "stop_reason"), stop, "{}", ran.at);
        }
    }
}

/// A STATED LIMIT, not wanted behaviour. A database that names Clang publishes
/// [`prints_and_asks`]: 7 before and after with Clang, 50 after with GCC. The
/// database's compiler decides, as in [`wrong_with_gcc`].
#[test]
fn known_limit_wp794_a_library_trait_that_only_gcc_answers_otherwise_is_published() {
    let case = prints_and_asks();
    for options in [ONE_PASS, &[LADDERS]] {
        let ran = case.run(&clang(), STANDARD, options);
        let image = if options == ONE_PASS {
            // No compiler is asked. The digest finds each reader equal, as Clang does.
            let [_, image] = moved(&ran, &clang(), STANDARD, [7, 7]);
            assert_eq!(movers(&ran.summary), Some(3), "{}", ran.at);
            assert_eq!(get_u64(&ran.summary, "decided_by_digest"), Some(2), "{}", ran.said);
            image
        } else {
            published(&ran, &clang(), "/u00.cpp", 3)
        };
        for gcc in gccs("a library trait in the closed world") {
            assert_eq!(value(&gcc, STANDARD, &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
            assert_eq!(value(&gcc, STANDARD, &image, "-O0"), 50, "{}", ran.at);
        }
    }
}

/// The lambda in the argument of an explicit instantiation, of
/// `wp569_ladder_limit_the_file_of_an_explicitly_instantiated_function` and of
/// `lambda-instantiation`. GCC 13 and 14 reject the SOURCE, so only a Clang
/// database publishes it, and there is no wrong program beside it: none was
/// found that Clang itself changes.
#[test]
fn wp794_an_explicit_instantiation_is_decided_by_the_comparison() {
    let _back_out = back_out::back_out();
    let main = "namespace legacy { int unrelated(); int elsewhere(); }
int main() { return legacy::unrelated() + legacy::elsewhere() + 7; }
";
    let [a, b] = instantiation();
    let files = [("dep/dep.h", DEP), (a.0, &a.1), (b.0, &b.1), ("m.cpp", main)];
    let kept = Case::new("instantiation", &files);
    let b = format!("{LAMBDA_INSTANTIATION}{USES}");
    let free = Case::new("instantiation-free", &[("b.cpp", &b), ("m.cpp", MOVES)]);
    let refused = "definition provided for explicit instantiation";
    for mode in MODES {
        for (case, reader, count) in [(&kept, "/a.cpp", 2), (&free, "/b.cpp", 1)] {
            let ran = case.run(&clang(), "c++20", &[mode]);
            moved(&ran, &clang(), "c++20", [7, 7]);
            decided_in(&ran, reader);
            assert_eq!(movers(&ran.summary), Some(count), "{}", ran.at);
            published(&compared(case, &clang(), mode), &clang(), reader, count);
            for gcc in gccs("an explicit instantiation with a lambda") {
                let mut build = (gcc.build)();
                build.arg(format!("-std={STANDARD}")).arg("-fsyntax-only");
                let out = build.arg(ran.root.join("src").join(&reader[1..])).output().unwrap();
                let said = String::from_utf8_lossy(&out.stderr);
                assert!(!out.status.success() && said.contains(refused), "{}: {said}", ran.at);
            }
        }
    }
}

/// `header-lambda` of `wp569_ladder_limit_the_files_that_include_a_refused_name`
/// stays refused: no edit reaches the two files, so there is no comparison that
/// could decide them.
#[test]
fn wp794_a_reader_that_no_edit_reaches_is_decided_by_the_comparison() {
    let mut files = vec![("dep/dep.h", DEP), ("m.cpp", "int main() { return 7; }\n")];
    let header = header_with(LAMBDA);
    files.extend(header.iter().map(|(path, text)| (*path, text.as_str())));
    let case = Case::new("no-edit", &files);
    for compiler in compilers() {
        let ran = case.run(&compiler, "c++20", &[LADDERS]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("reader_not_accepted"), "{}", ran.at);
        assert_eq!(movers(&ran.summary), Some(0), "{}", ran.at);
        let readers = rows(get_field(&ran.summary, "not_accepted").unwrap(), "readers");
        assert_eq!(readers.len(), 2, "{}: {readers:?}", ran.at);
        for reader in readers {
            let reason = get_field(reader, "reason").unwrap();
            let reason = ["reason", "detail"].map(|key| get_str(reason, key));
            assert_eq!(reason, [Some("undecided"), Some(NOT_REACHED)], "{}", ran.at);
        }
        assert_eq!(value(&compiler, "c++20", &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
    }
}
