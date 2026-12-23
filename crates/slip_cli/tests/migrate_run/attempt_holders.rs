//! WP-641 (`spec/landed/verify/WP-641.md`): programs of LLVM's sources in small.
//! A template is tried and fails in one image only, inside a local variable's
//! initialiser or a lambda. The value stays 7. The wrong twins are in
//! `verify_job/attempt_holders.rs`: this command does not make them.

use super::wp438_judge::run_with_standard;
use super::*;

/// The program's header that does not move.
const STAYS: &str = "#include \"dep/N.h\"\n";
/// The operator of `BitmaskEnum.h`.
const MASK: &str = "#include <type_traits>
namespace legacy { namespace N {
template <class E, class = void> struct is_mask : std::false_type {};
template <class E>
struct is_mask<E, std::enable_if_t<sizeof(E::LARGEST) >= 0>> : std::true_type {};
template <class E, class = std::enable_if_t<is_mask<E>::value>>
constexpr E operator|(E, E) { return E(50); }
} }
";
/// `ModuleSummaryIndex.h`: a local variable is made of two flags.
const INFO: &str = "namespace legacy { namespace N {
struct Info {
  enum Flags { ReadOnly = 2, WriteOnly = 5 };
  unsigned bad() const { unsigned Mask = ReadOnly | WriteOnly; return Mask; }
};
} }
";
/// `raw_ostream.h`: the template for a temporary stream fails for a variable.
const STREAM: &str = "#include <type_traits>
#include <utility>
namespace legacy { namespace N {
struct stream {
  int n = 0;
  stream &operator<<(int) { n = 50; return *this; }
  stream &operator<<(const char *) { n = 7; return *this; }
};
struct string_stream : stream {};
template <class O, class T>
std::enable_if_t<!std::is_reference_v<O> && std::is_base_of_v<stream, O>, O &&>
operator<<(O &&o, const T &t) { o << t; return std::move(o); }
} }
";
/// `ASSERT_NO_ERROR` in a lambda: the text of its argument is longer or
/// shorter after the move, and with it the array type that is tried.
const CHECK: &str = "#define CHECK(x) do { if (int e = x) return e; \
                     legacy::N::string_stream s; s << #x \": failed\"; r = s.n; } while (0)
namespace legacy { namespace N { inline int close(int) { return 0; } } }
namespace N {
int value() { int f = 0; auto l = [&] { int r = 0; CHECK(legacy::N::close(f)); return r; }; return l(); }
}
";
/// Known loss: a member of a local class.
const MEMBER: &str = "namespace legacy { namespace N { enum E { A = 2, B = 5 };
inline int f() { struct S { int g() { return A | B; } }; return S().g(); } } }
namespace N { int value() { return legacy::N::f(); } }
";
const VALUE: &str = "namespace N { int value() { return legacy::N::Info().bad(); } }\n";
const UNRELATED: &str = "namespace legacy { namespace N { inline int f() { return 7; } } }
namespace N { int value() { return legacy::N::f(); } }
";

/// A program: its name, its own text, and what `STAYS` holds.
type Program = (&'static str, String, &'static str);

/// Migrates the programs, a file each, in one run. Gives the summary, the
/// patch, and what the programs print before and after.
fn migrated(
    name: &str,
    programs: &[Program],
    standard: &str,
    options: &[&str],
) -> (Value, String, Vec<String>, Vec<String>) {
    let mut main = "extern \"C\" int printf(const char *, ...);\n".to_owned();
    let mut calls = String::new();
    let mut files = Vec::new();
    for (name, text, stays) in programs {
        let header = format!("dep/{name}.h");
        files.push((format!("{name}.cpp"), text.replace('N', name)));
        files.push((header, format!("#pragma once\n{stays}").replace('N', name)));
        writeln!(main, "namespace {name} {{ int value(); }}").unwrap();
        writeln!(calls, "printf(\"{name} %d\\n\", {name}::value());").unwrap();
    }
    write!(main, "int main() {{\n{calls}}}\n").unwrap();
    let files: Vec<_> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let root = test_root(&format!("attempt-holders-{name}-{standard}"));
    let summary = run_with_standard(&root, "", &main, "", &files, options, standard);
    let printed = |image: &str, vfs: bool| -> Vec<String> {
        let program = root.join(image);
        let mut clang = oracle::oracle().link();
        clang.arg("-w").arg(format!("-std={standard}")).arg("-I").arg(root.join("src"));
        if vfs {
            clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        clang.arg(root.join("src/m.cpp"));
        for (name, ..) in programs {
            clang.arg(root.join(format!("src/{name}.cpp")));
        }
        let out = clang.arg("-o").arg(&program).output().unwrap();
        assert!(out.status.success(), "{image}: {}", String::from_utf8_lossy(&out.stderr));
        let out = proc::program(program).output().unwrap();
        String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect()
    };
    let (before, after) = (printed("pre", false), printed("post", true));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, patch, before, after)
}

fn sevens(programs: &[Program]) -> Vec<String> {
    programs.iter().map(|(name, ..)| format!("{name} 7")).collect()
}

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

#[test]
fn an_attempt_in_a_local_variable_or_a_lambda_keeps_no_program_back() {
    let programs = [
        ("operator_stays", format!("{STAYS}{INFO}{VALUE}"), MASK),
        ("flags_stay", format!("{MASK}{STAYS}{VALUE}"), INFO),
        ("literal", format!("{STAYS}{CHECK}"), STREAM),
        ("unrelated", UNRELATED.to_owned(), ""),
    ];
    for standard in STANDARDS {
        for (name, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
            let (summary, patch, before, after) = migrated(name, &programs, standard, options);
            let what = format!("{name}, {standard}: {summary:?}");
            assert_eq!((before, after), (sevens(&programs), sevens(&programs)), "{what}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{what}");
            for (program, ..) in &programs {
                assert!(patch.contains(&format!("+++ {program}.cpp")), "{what}\n{patch}");
            }
        }
    }
}

#[test]
fn known_loss_an_attempt_in_a_member_of_a_local_class_keeps_the_run_back() {
    let programs =
        [("member", format!("{STAYS}{MEMBER}"), MASK), ("unrelated", UNRELATED.to_owned(), "")];
    for standard in STANDARDS {
        let (summary, patch, before, after) =
            migrated("member", &programs, standard, &["--site-ladders"]);
        assert_eq!((before, after), (sevens(&programs), sevens(&programs)), "{standard}");
        let reason = get_str(&summary, "stop_reason");
        assert_eq!(reason, Some("reader_not_accepted"), "{standard}: {summary:?}");
        assert_eq!(patch, "", "{standard}");
    }
}
