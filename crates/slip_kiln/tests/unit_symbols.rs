//! `slip_kiln::unit_symbols` (`spec/landed/exec/WP-851.md`): the front end's
//! list of a unit's symbols, asked for the compiler of a command.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames as _;
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with};
use slip_kiln::unit_symbols::{
    Compiler, Family, Reason, Role, Rows, Subject, UnitSymbol, compiler_of, rows,
};
use slip_model::Command;

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;

use common::oracle::{self, LlvmTool, Subject as Program};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// What the brief of this package compiles. `use` is there so that each
/// compiler writes `h`.
const MAIN: &str = "\
namespace legacy {
struct S { S(); ~S(); int f(int) const; };
S::S() {}
S::~S() {}
int S::f(int x) const { return x; }
int g(const S &s) { return s.f(1); }
inline int h(unsigned n) { static const char T[] = \"0123\"; return T[n & 3]; }
extern thread_local unsigned t;
thread_local unsigned t = 0;
}
int use(unsigned n) { return legacy::h(n) + legacy::t; }
";

fn parsed<R>(source: &str, standard: &str, level: u32, f: impl FnOnce(&Parsed<'_>) -> R) -> R {
    let files = [("main.cpp", source)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: standard };
    let level = format!("-fclang-compat={level}");
    let target = format!("{}-unknown-linux-gnu", std::env::consts::ARCH);
    let extra = Extra { args: &[&level], target: Some(&target), ..Extra::default() };
    parse_with(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{standard}: {}", p.diagnostics);
        f(p)
    })
    .unwrap()
}

fn command(words: &[&str]) -> Command {
    let argv = ["a compiler"].iter().chain(words).map(|word| word.as_bytes().to_vec()).collect();
    Command { directory: b"/".to_vec(), argv, env: Vec::new() }
}

fn clang(words: &[&str]) -> Option<Compiler> {
    compiler_of(&command(words), Family::Clang, 19)
}

/// The two ABI flags of `words`, `-fabi-version` first.
fn flags(words: &[&str]) -> Option<(Option<u32>, Option<u32>)> {
    clang(words).map(|c| (c.abi.fabi_version, c.abi.clang_abi_compat))
}

fn has_name(rows: &Rows) -> bool {
    rows.rows.iter().any(|(_, _, name)| name.is_ok())
}

/// What a row belongs to and its role, without the answer.
fn places(rows: &Rows) -> Vec<(Subject, Role)> {
    rows.rows.iter().map(|(subject, role, _)| (*subject, role.clone())).collect()
}

/// `spec/landed/exec/WP-851.md`, "The compiler of a command".
#[test]
fn flags_of_a_command_are_read() {
    assert_eq!(flags(&["-c", "a.cpp"]), Some((None, None)));
    assert_eq!(flags(&["-fabi-version=11"]), Some((Some(11), None)));
    assert_eq!(flags(&["-fabi-version=0"]), Some((Some(0), None)));
    assert_eq!(flags(&["-fclang-abi-compat=17"]), Some((None, Some(17))));
    assert_eq!(flags(&["-fclang-abi-compat=19.1"]), Some((None, Some(19))));
    assert_eq!(flags(&["-fclang-abi-compat=latest"]), Some((None, None)));
    // The last of two.
    assert_eq!(flags(&["-fabi-version=11", "-fabi-version=0"]), Some((Some(0), None)));
    let two = ["-fclang-abi-compat=17", "-fclang-abi-compat=18", "-fabi-version=2"];
    assert_eq!(flags(&two), Some((Some(2), Some(18))));
    assert_eq!(flags(&["-fclang-abi-compat=17", "-fclang-abi-compat=latest"]), flags(&[]));
    assert_eq!(flags(&["-fclang-abi-compat=x", "-fclang-abi-compat=18"]), Some((None, Some(18))));
    // No number.
    for value in ["", "x", "-1", "+1", "1x", "0x10", "99999999999", "1.0"] {
        assert_eq!(clang(&[&format!("-fabi-version={value}")]), None, "{value:?}");
    }
    for value in ["", "x", "19.", ".1", "19.x", "19.1.7", "+19", "Latest"] {
        assert_eq!(clang(&[&format!("-fclang-abi-compat={value}")]), None, "{value:?}");
    }
    // A whole word, whatever is before it.
    assert_eq!(flags(&["-D-fabi-version=11", "-fabi-version", "11"]), Some((None, None)));
    // The family and the version are the caller's.
    let gnu = compiler_of(&command(&["-fabi-version=11"]), Family::Gnu, 14).unwrap();
    assert_eq!((gnu.family, gnu.version, gnu.abi.fabi_version), (Family::Gnu, 14, Some(11)));
}

/// `spec/landed/exec/WP-851.md`, "The compiler of a command": as `clang++ -###`
/// orders them, a word behind `-Xclang` is after each that is not.
#[test]
fn a_flag_behind_xclang_counts_as_clang_takes_it() {
    const FLAG: &str = "-fclang-abi-compat=";
    let cases: [(&[&str], u32); 5] = [
        (&["-Xclang", "-fclang-abi-compat=17"], 17),
        (&["-fclang-abi-compat=18", "-Xclang", "-fclang-abi-compat=17"], 17),
        (&["-Xclang", "-fclang-abi-compat=17", "-fclang-abi-compat=18"], 17),
        (&["-Xclang", "-fclang-abi-compat=16", "-Xclang", "-fclang-abi-compat=17"], 17),
        // The last word behind `-Xclang` is another option.
        (&["-Xclang", "-fclang-abi-compat=17", "-Xclang", "-disable-llvm-passes"], 17),
    ];
    for (words, value) in cases {
        assert_eq!(flags(words), Some((None, Some(value))), "{words:?}");
        let mut clang = oracle::oracle().compile();
        let said = clang.args(["-###", "-c", "-x", "c++", "/dev/null"]).args(words).output();
        let said = String::from_utf8(said.unwrap().stderr).unwrap();
        let taken = said.split(FLAG).last().unwrap().split('"').next();
        assert_eq!(taken, Some(&value.to_string()[..]), "{words:?}: {said}");
    }
}

/// `spec/landed/exec/WP-851.md`, "The compiler of a command": a word that can
/// hold a flag in another written form names no compiler, wherever it is.
#[test]
fn unit_symbols_abi_flag_in_another_written_form() {
    let forms: [&[&str]; 14] = [
        &["--config", "flags.cfg"],
        &["--config=flags.cfg"],
        &["--config-user-dir=dir"],
        &["--config-system-dir=dir"],
        &["-Wp,-fabi-version=11"],
        &["-Wp,--abi-version=11"],
        &["-Wp,-fclang-abi-compat=17"],
        &["-Wp,-DX,-fclang-abi-compat=17"],
        &["-Wp,@flags.rsp"],
        &["-Wp,-I,@flags.rsp"],
        &["-Xclang=-fclang-abi-compat=17"],
        &["-Xclang=-disable-llvm-passes"],
        &["--abi-version=11"],
        &["--abi-version", "11"],
    ];
    for form in forms {
        for family in [Family::Clang, Family::Gnu] {
            let of = |words: &[&str]| compiler_of(&command(words), family, 19);
            assert_eq!(of(form), None, "{family:?}: {form:?}");
            assert_eq!(of(&[&["-c"], form, &["a.cpp"]].concat()), None, "{family:?}: {form:?}");
            // A flag that is read does not cure it.
            let read = [form, &["-fclang-abi-compat=latest", "-fabi-version=0"]].concat();
            assert_eq!(of(&read), None, "{family:?}: {form:?}");
        }
    }
    // A flag of the preprocessor alone, and a word that only holds the text.
    for words in [["-Wp,-DX", "-Wp,-MD,a.d"], ["-DX=-Wp,-fabi-version", "-DY=--config="]] {
        assert_eq!(flags(&words), Some((None, None)), "{words:?}");
    }
    // The program is no word of its options.
    let mut program = command(&["-c", "a.cpp"]);
    program.argv[0] = b"--config".to_vec();
    assert_eq!(compiler_of(&program, Family::Clang, 19), Some(Compiler::clang(19)));
    for standard in STANDARDS {
        parsed(MAIN, standard, 19, |p| {
            assert!(has_name(&rows(p.ast, 19, clang(&[]))), "{standard}");
            for form in forms {
                assert!(!has_name(&rows(p.ast, 19, clang(form))), "{standard}: {form:?}");
            }
        });
    }
}

/// `spec/landed/exec/WP-851.md`, "The rows".
#[test]
fn another_level_names_nothing() {
    for standard in STANDARDS {
        for (level, asked) in [(22, 19), (19, 22)] {
            parsed(MAIN, standard, level, |p| {
                let other = rows(p.ast, level, Some(Compiler::clang(asked)));
                assert!(!has_name(&other), "{standard}: {other:?}");
                let own = rows(p.ast, level, Some(Compiler::clang(level)));
                assert!(has_name(&own), "{standard}: {own:?}");
                assert_eq!(places(&other), places(&own), "{standard}");
                for ((_, _, other), (_, _, own)) in other.rows.iter().zip(&own.rows) {
                    // A row without a name keeps its reason.
                    let reason = own.as_ref().err().copied().unwrap_or(Reason::NotModelled);
                    assert_eq!(*other, Err(reason), "{standard}");
                }
                // The level is Clang's alone.
                assert!(has_name(&rows(p.ast, level, Some(Compiler::gnu(14)))), "{standard}");
            });
        }
    }
}

/// `spec/landed/exec/WP-851.md`, "The rows".
#[test]
fn an_unknown_compiler_names_nothing() {
    let of =
        |words: &[&str], family, major| Some(compiler_of(&command(words), family, major).unwrap());
    let unknown = [
        (18, of(&[], Family::Clang, 18)),
        (19, of(&[], Family::Gnu, 12)),
        (19, of(&["-fabi-version=11"], Family::Clang, 19)),
        (19, of(&["-fabi-version=11"], Family::Gnu, 14)),
        (19, of(&["-fclang-abi-compat=17"], Family::Clang, 19)),
        (19, None),
    ];
    for standard in STANDARDS {
        parsed(MAIN, standard, 19, |p| {
            let known = rows(p.ast, 19, Some(Compiler::clang(19)));
            assert!(has_name(&known), "{standard}: {known:?}");
            for (level, compiler) in unknown {
                let rows = rows(p.ast, level, compiler);
                assert!(!has_name(&rows), "{standard}: {compiler:?}: {rows:?}");
                assert_eq!(places(&rows), places(&known), "{standard}: {compiler:?}");
                assert!(!rows.panicked);
            }
        });
    }
}

/// `spec/landed/exec/WP-851.md`, "The rows": without a compiler a row that has
/// no name keeps its own reason.
#[test]
fn unit_symbols_without_a_compiler_each_reason_is_kept() {
    let source = "struct D { D(); };\nstruct E { E() = delete; };\ninline D d;\n";
    for standard in STANDARDS {
        parsed(source, standard, 22, |p| {
            let own = rows(p.ast, 22, Some(Compiler::clang(22)));
            let none = rows(p.ast, 22, None);
            assert_eq!(places(&none), places(&own), "{standard}");
            let reasons = own.rows.iter().filter_map(|(_, _, name)| name.as_ref().err());
            assert!(reasons.clone().any(|r| *r != Reason::NotModelled), "{standard}: {own:?}");
            for ((_, _, none), (_, _, own)) in none.rows.iter().zip(&own.rows) {
                let reason = own.as_ref().err().copied().unwrap_or(Reason::NotModelled);
                assert_eq!(*none, Err(reason), "{standard}");
            }
        });
    }
}

/// The qualified name of a declaration as the program writes it. A structor
/// has the name of its kind.
fn entity(ast: &Ast, d: DeclId) -> String {
    let mut parts = Vec::new();
    let mut at = Some(d);
    while let Some(d) = at {
        let node = ast.decls.get(d);
        match node.name().as_ident() {
            Some(name) => parts.push(name.as_str(ast.symbols()).to_owned()),
            None if d == ast.tu => {}
            None => parts.push(format!("{:?}", node.kind())),
        }
        at = node.ctx();
    }
    parts.reverse();
    parts.join("::")
}

/// The names of the `Ok` rows, and the entities that have each.
fn named(ast: &Ast, rows: &[UnitSymbol]) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for (subject, _, name) in rows {
        let Ok(name) = name else { continue };
        let entity = match subject {
            Subject::Decl(d) => entity(ast, *d),
            Subject::Type(ty) => format!("{ty:?}"),
        };
        let name = String::from_utf8(name.as_bytes().to_vec()).unwrap();
        out.entry(name).or_default().insert(entity);
    }
    out
}

/// Every symbol that the three compilers define for [`MAIN`], and whose it is.
const SYMBOLS: [(&str, &str); 11] = [
    ("_Z3usej", "use"),
    ("_ZN6legacy1SC1Ev", "legacy::S::CXXConstructor"),
    ("_ZN6legacy1SC2Ev", "legacy::S::CXXConstructor"),
    ("_ZN6legacy1SD1Ev", "legacy::S::CXXDestructor"),
    ("_ZN6legacy1SD2Ev", "legacy::S::CXXDestructor"),
    ("_ZN6legacy1gERKNS_1SE", "legacy::g"),
    ("_ZN6legacy1hEj", "legacy::h"),
    ("_ZN6legacy1tE", "legacy::t"),
    ("_ZNK6legacy1S1fEi", "legacy::S::f"),
    ("_ZTWN6legacy1tE", "legacy::t"),
    ("_ZZN6legacy1hEjE1T", "legacy::h::T"),
];

/// The symbols that the object of [`MAIN`] defines.
fn defined(program: &mut std::process::Command, standard: &str) -> BTreeSet<String> {
    let root = case_scratch::Scratch::in_test_root_or_temp("unit-symbols").unwrap();
    let (source, object) = (root.path().join("main.cpp"), root.path().join("main.o"));
    std::fs::write(&source, MAIN).unwrap();
    program.env("PATH", std::env::var_os("PATH").unwrap());
    program.arg(format!("-std={standard}")).arg("-c").arg(&source).arg("-o").arg(&object);
    let made = program.output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let mut nm = oracle::oracle().tool(LlvmTool::Nm);
    let listed =
        nm.args(["--defined-only", "--format=just-symbols"]).arg(&object).output().unwrap();
    assert!(listed.status.success(), "{}", String::from_utf8_lossy(&listed.stderr));
    String::from_utf8(listed.stdout).unwrap().lines().map(str::to_owned).collect()
}

/// `spec/landed/exec/WP-851.md`, "The rows". `unnamed` are the symbols of the
/// object for which the front end gives no name.
fn names_are_those_of(
    compiler: Compiler,
    program: impl Fn() -> std::process::Command,
    unnamed: &[&str],
) {
    let owners = BTreeMap::from(SYMBOLS);
    // The level of a unit that `g++` compiles is no part of the question.
    let level = if compiler.family == Family::Clang { compiler.version } else { 22 };
    for standard in STANDARDS {
        let at = format!("{compiler:?} {standard}");
        let defined = defined(&mut program(), standard);
        let named = parsed(MAIN, standard, level, |p| {
            let rows = rows(p.ast, level, Some(compiler));
            assert!(!rows.panicked, "{at}");
            named(p.ast, &rows.rows)
        });
        for symbol in &defined {
            let owner = owners.get(&symbol[..]).unwrap_or_else(|| panic!("{at}: {symbol}"));
            match named.get(symbol) {
                Some(of) => {
                    assert_eq!(*of, BTreeSet::from([(*owner).to_owned()]), "{at}: {symbol}");
                    assert!(!unnamed.contains(&&symbol[..]), "{at}: {symbol} has a name");
                }
                None => assert!(unnamed.contains(&&symbol[..]), "{at}: {symbol}: {named:?}"),
            }
        }
        assert!(unnamed.iter().all(|symbol| defined.contains(*symbol)), "{at}: {defined:?}");
        // A name that this object does not define is no other entity's either.
        for (name, of) in &named {
            assert_eq!(of.len(), 1, "{at}: {name}: {of:?}");
            if let Some(owner) = owners.get(&name[..]) {
                assert!(of.contains(*owner), "{at}: {name}: {of:?}");
            }
        }
    }
}

/// `spec/landed/exec/WP-851.md`, "The rows".
#[test]
fn the_names_are_those_of_the_compiler() {
    names_are_those_of(Compiler::clang(19), || oracle::oracle().compile(), &[]);
    for version in [13, 14] {
        let name = format!("g++-{version}");
        let Some(program) = oracle::find_subject(&[&name]) else {
            println!("SKIP: no {name} on PATH");
            continue;
        };
        names_are_those_of(Compiler::gnu(version), || Program::command(&program), &[]);
    }
}

/// `spec/landed/exec/WP-851.md`, "Start-up facts".
#[test]
fn rows_without_start_up_facts() {
    let source = "struct D { D(); };\ninline D d;\n";
    for standard in STANDARDS {
        parsed(source, standard, 19, |p| {
            let rows = rows(p.ast, 19, Some(Compiler::clang(19))).rows;
            let guard = rows.iter().find(|(_, role, _)| *role == Role::Guard);
            let Some((Subject::Decl(d), _, name)) = guard else { panic!("{standard}: {rows:?}") };
            assert_eq!(entity(p.ast, *d), "d", "{standard}");
            assert_eq!(*name, Err(Reason::NotComputed), "{standard}");
        });
    }
}

/// `spec/landed/exec/WP-851.md`, "Start-up facts": these rows are answered
/// without the facts, one with a name and one with another reason.
#[test]
fn unit_symbols_rows_that_need_no_start_up_facts() {
    let declared = "extern thread_local int x;\nint f() { return x; }\n";
    let internal = "struct D { D(); };\nnamespace { inline D d; }\nvoid *f() { return &d; }\n";
    let answers = |source, standard, compiler, asked: Role| {
        parsed(source, standard, 19, |p| {
            let of_role = rows(p.ast, 19, Some(compiler)).rows.into_iter().filter(|r| r.1 == asked);
            of_role.map(|(_, _, name)| name).collect::<Vec<_>>()
        })
    };
    for standard in STANDARDS {
        for compiler in [Compiler::clang(19), Compiler::gnu(14)] {
            let at = format!("{standard}: {compiler:?}");
            let init = answers(declared, standard, compiler, Role::TlsInit);
            let [Ok(name)] = &init[..] else { panic!("{at}: {init:?}") };
            assert_eq!(name.as_bytes(), b"_ZTH1x", "{at}");
            let guard = answers(internal, standard, compiler, Role::Guard);
            assert_eq!(guard, [Err(Reason::NoSymbol)], "{at}");
        }
    }
}

/// `spec/landed/exec/WP-851.md`, "The level": the front end answers 19 whatever
/// the unit was parsed at. When it records the level this fails: turn it, and
/// drop the `level` of [`rows`].
#[test]
fn a_unit_does_not_record_its_level() {
    for level in [19, 22] {
        assert_eq!(parsed(MAIN, "c++20", level, |p| p.ast.clang_compat()), 19, "{level}");
    }
}
