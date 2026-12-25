//! WP-584. A class and the function that its namespace gives it (an
//! operator, `swap`, `hash_value`, `begin`) end up in different namespaces.
//! A template in a third namespace then finds another function or none.
//!
//! Each program is one unit of one run, so each has its own reader, and that
//! reader has to be rejected by its own row. The answers of the image that
//! the run refused are checked with Clang.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{Then, first_answer, stays};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// What the reader of a program is rejected for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    /// Verify's `DerivedChanged`. The unit builds, with another answer.
    Changed,
    /// `finding`: the lookup of a member template changed. The answer is
    /// another one if the template is used with such a type.
    Pattern { same_answer: bool },
    /// The unit no longer builds.
    Diagnostic,
}
use Row::{Changed, Diagnostic, Pattern};

/// `@` stands for the program's number, because all are linked together.
#[derive(Clone)]
struct Program {
    name: String,
    headers: &'static [&'static str],
    /// Before the namespace.
    before: String,
    /// `Arg@` up to its last member.
    class: String,
    free: String,
    /// True before the run, for the right function.
    right: String,
    /// The class moves and this function is kept by the policy. Without it
    /// the class stays, for a member that no unit defines.
    keep: Option<&'static str>,
    row: Row,
}

const EQUAL: &str =
    "inline bool operator==(const Arg@ &a, const Arg@ &b) { return a.k == b.k && a.v == b.v; }";
const LESS: &str = "inline bool operator<(const Arg@ &a, const Arg@ &b) { return a.v < b.v; }";
const SWAP: &str = "inline int swaps@ = 0;
inline void swap(Arg@ &a, Arg@ &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps@; }";
const HASH: &str = "inline int hash_value(const Arg@ &a) { return a.v; }";
const PRINT: &str = "inline std::ostream &operator<<(std::ostream &o, const Arg@ &a) \
                     { return o << \"v\" << a.v; }";
const BEGIN: &str = "inline int one@[1], two@[2];
inline int *begin(Arg@ &) { return two@; }
inline int *end(Arg@ &) { return two@ + 2; }";

const KEEP_EQUAL: &str = "legacy::operator==(const legacy::Arg@ &, const legacy::Arg@ &)";
const KEEP_LESS: &str = "legacy::operator<(const legacy::Arg@ &, const legacy::Arg@ &)";
const KEEP_SWAP: &str = "legacy::swap(legacy::Arg@ &, legacy::Arg@ &)";
const KEEP_HASH: &str = "legacy::hash_value(const legacy::Arg@ &)";
const KEEP_PRINT: &str = "legacy::operator<<(std::basic_ostream<char> &, const legacy::Arg@ &)";

/// How a use can go on without the function: `(name, before the namespace,
/// base, members)`. `argument` is a template argument's namespace, `none`
/// has nothing to fall back to.
type Fallback = (&'static str, &'static str, &'static str, &'static str);
const EQUAL_FALLBACKS: &[Fallback] = &[
    (
        "base",
        "namespace base@ { struct B { int k = 0; };
inline bool operator==(const B &, const B &) { return true; } }",
        " : base@::B",
        "",
    ),
    (
        "global-base",
        "struct GB@ { int k = 0; };
inline bool operator==(const GB@ &, const GB@ &) { return true; }",
        " : GB@",
        "",
    ),
    ("conversion", "", "", "int k = 0; operator int() const { return k; }"),
    (
        "argument",
        "namespace oth@ { struct T {};
template <class X> bool operator==(const X &, const X &) { return true; } }",
        "<oth@::T>",
        "int k = 0;",
    ),
    (
        "member-of-base",
        "namespace base@ { struct B { int k = 0; bool operator==(const B &) const { return true; } }; }",
        " : base@::B",
        "",
    ),
    (
        "moving-base",
        "namespace legacy { struct B@ { int k = 0; void print() const; };
inline bool operator==(const B@ &, const B@ &) { return true; }
inline void showb@(const B@ &b) { if (false) b.print(); } }",
        " : B@",
        "",
    ),
    ("none", "", "", "int k = 0;"),
];
const LESS_FALLBACKS: &[Fallback] = &[
    (
        "base",
        "namespace base@ { struct B { int k = 0; };
inline bool operator<(const B &, const B &) { return false; } }",
        " : base@::B",
        "",
    ),
    (
        "global-base",
        "struct GB@ { int k = 0; };
inline bool operator<(const GB@ &, const GB@ &) { return false; }",
        " : GB@",
        "",
    ),
    ("conversion", "", "", "int k = 0; operator int() const { return k; }"),
    (
        "argument",
        "namespace oth@ { struct T {};
template <class X> bool operator<(const X &, const X &) { return false; } }",
        "<oth@::T>",
        "int k = 0;",
    ),
    ("none", "", "", "int k = 0;"),
];
/// Needs C++20.
const SPACESHIP: Fallback = (
    "spaceship",
    "#include <compare>
namespace base@ { struct B { int k = 0; auto operator<=>(const B &) const = default; }; }",
    " : base@::B",
    "",
);

type Use = (&'static str, &'static [&'static str], &'static str);
const EQUAL_USES: &[Use] = &[
    ("equal", &["algorithm"], "!std::equal(&a, &a + 1, &b)"),
    ("tuple", &["tuple"], "!(std::tie(a, a) == std::tie(b, b))"),
    ("find", &["algorithm"], "std::find(&a, &a + 1, b) == &a + 1"),
    ("equal_to", &["functional"], "!std::equal_to<Arg@>()(a, b)"),
    ("pair", &["utility"], "!(std::make_pair(a, 1) == std::make_pair(b, 1))"),
    ("vector", &["vector"], "!(std::vector<Arg@>{a} == std::vector<Arg@>{b})"),
    ("optional", &["optional"], "!(std::optional<Arg@>(a) == std::optional<Arg@>(b))"),
];
const LESS_USES: &[Use] = &[
    ("less", &["functional"], "std::less<Arg@>()(a, b)"),
    ("set", &["set"], "std::set<Arg@>{a, b}.size() == 2"),
    (
        "sort",
        &["algorithm"],
        "[&] { Arg@ x[] = {b, a}; std::sort(x, x + 2); return x[0].v == 1; }()",
    ),
    ("tuple", &["tuple"], "std::tie(a, b) < std::tie(b, a)"),
];
const ITER_SWAP: &str = "[&] { std::iter_swap(&a, &b); return swaps@ == 1; }()";
const COPY: &str = "[&] { std::ostringstream s; \
                    std::copy(&a, &a + 1, std::ostream_iterator<Arg@>(s)); \
                    return s.str() == \"v1\"; }()";
const STREAM: &[&str] = &["algorithm", "iterator", "sstream"];
const GET: &str = "gen@::get(a) == 1";

fn program(
    name: &str,
    headers: &'static [&'static str],
    (fallback, before, base, members): Fallback,
    free: &str,
    right: &str,
) -> Program {
    let class = if fallback == "argument" {
        format!("template <class P> struct ArgT@ {{ int v = 0; {members}")
    } else {
        format!("struct Arg@{base} {{ int v = 0; {members}")
    };
    Program {
        name: name.into(),
        headers,
        before: format!("{before}\n"),
        class,
        free: free.into(),
        right: right.into(),
        keep: None,
        row: if matches!(fallback, "none" | "moving-base") { Diagnostic } else { Changed },
    }
}

fn with(before: &'static str, base: &'static str, members: &'static str) -> Fallback {
    ("", before, base, members)
}

fn equal(fallback: Fallback, (name, headers, right): Use) -> Program {
    program(&format!("equal-{}-{name}", fallback.0), headers, fallback, EQUAL, right)
}

fn less(fallback: Fallback, (name, headers, right): Use) -> Program {
    program(&format!("less-{}-{name}", fallback.0), headers, fallback, LESS, right)
}

/// The class moves, and `function` stays by the policy.
fn kept(mut program: Program, function: &'static str) -> Program {
    program.name = format!("kept-{}", program.name);
    program.keep = Some(function);
    program
}

/// `hash_value` has no operator's built-in meaning, and needs no header.
fn hashes() -> Vec<Program> {
    let get = "template <class X> int get(const X &x) { return hash_value(x); }";
    let generic = "template <class X> int hash_value(const X &) { return 0; }";
    let hash = |name: &str, before: String, base, members, row| Program {
        before: format!("{before}\n"),
        row,
        ..program(name, &[], with("", base, members), HASH, GET)
    };
    vec![
        hash(
            "hash-conversion",
            format!("namespace gen@ {{ inline int hash_value(long) {{ return 0; }} {get} }}"),
            "",
            "operator long() const { return 0; }",
            Changed,
        ),
        hash(
            "hash-none",
            format!("namespace gen@ {{ inline int hash_value(long) {{ return 0; }} {get} }}"),
            "",
            "",
            Diagnostic,
        ),
        hash(
            "hash-base",
            format!(
                "namespace base@ {{ struct B {{ int k = 0; }};
inline int hash_value(const B &) {{ return 0; }} }}
namespace gen@ {{ {get} }}"
            ),
            " : base@::B",
            "",
            Changed,
        ),
        hash("hash-generic", format!("namespace gen@ {{ {generic} {get} }}"), "", "", Changed),
        hash(
            "hash-generic-moves",
            format!("namespace legacy {{ {generic} }}\nnamespace gen@ {{ {get} }}"),
            "",
            "",
            Diagnostic,
        ),
    ]
}

/// A member template of the class that stays compares two values of a type
/// from elsewhere. The function that it finds by plain lookup moves.
fn members() -> Vec<Program> {
    let values = [
        ("none", "struct V { int v = 0; int k = 0; };", ""),
        (
            "conversion",
            "struct V { int v = 0; int k = 0; operator int() const { return k; } };",
            "",
        ),
        (
            "global",
            "struct V { int v = 0; int k = 0; };",
            "inline bool operator!=(const oth@::V &, const oth@::V &) { return false; }
inline bool pick@(const oth@::V &, const oth@::V &) { return false; }",
        ),
        (
            "base",
            "struct B { int k = 0; }; struct V : B { int v = 0; };
inline bool operator!=(const B &, const B &) { return false; }
inline bool pick@(const B &, const B &) { return false; }",
            "",
        ),
        (
            "generic",
            "struct V { int v = 0; int k = 0; };
template <class X> bool operator!=(const X &, const X &) { return false; }
template <class X> bool pick@(const X &, const X &) { return false; }",
            "",
        ),
    ];
    let mut all = Vec::new();
    for (kind, expression) in [("operator", "x != y"), ("call", "pick@(x, y)")] {
        let free =
            "inline bool operator!=(const oth@::V &a, const oth@::V &b) { return a.v != b.v; }
inline bool pick@(const oth@::V &a, const oth@::V &b) { return a.v != b.v; }";
        let class = format!(
            "struct Arg@ {{ int v = 0; \
             template <class T> bool conv(T x, T y) const {{ return {expression}; }}"
        );
        let mut add = |name: &str, value: &str, outside: &str, more: &str, right: &str, row| {
            all.push(Program {
                name: format!("member-{kind}-{name}"),
                headers: &[],
                before: format!(
                    "namespace oth@ {{ {value} }}\n{outside}\nnamespace legacy {{\n{free}\n{more}\n}}\n"
                ),
                class: class.clone(),
                free: String::new(),
                right: right.into(),
                keep: None,
                row,
            });
        };
        for (name, value, outside) in values {
            let int = "inline bool pick@(int, int) { return false; }";
            let outside = if (kind, name) == ("call", "conversion") { int } else { outside };
            let row = if name == "none" { Diagnostic } else { Pattern { same_answer: false } };
            let right = "[&] { oth@::V x, y; y.v = 1; return a.conv(x, y); }()";
            add(name, value, outside, "", right, row);
        }
        let same = Pattern { same_answer: true };
        let value = values[0].1;
        add("unused", value, "", "", "a.v == 1", same);
        if kind == "call" {
            let int = "inline bool pick@(int a, int b) { return a != b; }";
            add("int", value, "", int, "a.conv(1, 2)", Diagnostic);
        } else {
            add("int", value, "", "", "a.conv(1, 2)", same);
        }
    }
    all
}

fn iter_swap(name: &str, fallback: Fallback) -> Program {
    program(name, &["algorithm"], fallback, SWAP, ITER_SWAP)
}

fn copy(name: &str, fallback: Fallback) -> Program {
    let row = if fallback == with("", "", "") { Diagnostic } else { Changed };
    Program { row, ..program(name, STREAM, fallback, PRINT, COPY) }
}

/// The 73 programs that C++17 can say, and the seven that C++20 adds.
fn all() -> Vec<Program> {
    let mut all = Vec::new();
    for &fallback in EQUAL_FALLBACKS {
        let uses = match fallback.0 {
            "base" | "none" => EQUAL_USES,
            // `std::tie` has two exact matches there before the run.
            "argument" => &EQUAL_USES[..1],
            _ => &EQUAL_USES[..2],
        };
        all.extend(uses.iter().map(|&u| equal(fallback, u)));
    }
    for &fallback in LESS_FALLBACKS {
        let uses = if fallback.0 == "base" { LESS_USES } else { &LESS_USES[..2] };
        all.extend(uses.iter().map(|&u| less(fallback, u)));
    }
    let base = "namespace base@ { struct B { int k = 0; }; inline void swap(B &, B &) {} }";
    all.push(iter_swap("swap-generic", with("", "", "")));
    all.push(iter_swap("swap-base", with(base, " : base@::B", "")));
    all.extend(hashes());
    let base = "#include <ostream>
namespace base@ { struct B { int k = 0; };
inline std::ostream &operator<<(std::ostream &o, const B &) { return o; } }";
    let int = with("", "", "operator int() const { return 0; }");
    all.push(copy("print-conversion", int));
    all.push(copy("print-base", with(base, " : base@::B", "")));
    all.push(copy("print-none", with("", "", "")));

    for &fallback in EQUAL_FALLBACKS {
        if !matches!(fallback.0, "member-of-base" | "moving-base") {
            all.push(kept(equal(fallback, EQUAL_USES[0]), KEEP_EQUAL));
        }
    }
    for &fallback in LESS_FALLBACKS {
        all.push(kept(less(fallback, LESS_USES[0]), KEEP_LESS));
    }
    all.push(kept(iter_swap("swap-generic", with("", "", "")), KEEP_SWAP));
    let [conversion, _, _, generic, _] = <[_; 5]>::try_from(hashes()).ok().unwrap();
    all.push(kept(conversion, KEEP_HASH));
    all.push(kept(generic, KEEP_HASH));
    all.push(kept(copy("print-conversion", int), KEEP_PRINT));
    all.extend(members());

    all.extend(EQUAL_USES[..2].iter().map(|&u| equal(SPACESHIP, u)));
    all.extend(LESS_USES[..2].iter().map(|&u| less(SPACESHIP, u)));
    let ranges: &[&str] = &["ranges", "utility"];
    let swap = "[&] { std::ranges::swap(a, b); return swaps@ == 1; }()";
    all.push(Program {
        row: Pattern { same_answer: false },
        ..program("swap-ranges", ranges, with("", "", ""), SWAP, swap)
    });
    let distance = "std::ranges::distance(a) == 2";
    let base = "namespace base@ { inline int zz[1]; struct B { int k = 0; };
inline int *begin(B &) { return zz; } inline int *end(B &) { return zz + 1; } }";
    all.push(program("begin-base", ranges, with(base, " : base@::B", ""), BEGIN, distance));
    all.push(Program {
        row: Diagnostic,
        ..program("begin-none", ranges, with("", "", ""), BEGIN, distance)
    });
    all
}

struct Files {
    units: Vec<(String, String)>,
    main: String,
    policy: String,
}

/// `split` is whether the class and its function go different ways.
fn files(programs: &[Program], split: bool) -> Files {
    let mut files =
        Files { units: Vec::new(), main: "namespace legacy {\n".into(), policy: String::new() };
    let mut calls = String::new();
    for (i, p) in programs.iter().enumerate() {
        let stays = split && p.keep.is_none();
        let (print, show) = if stays {
            (" void print() const;", "void show@(const Arg@ &a) { if (false) a.print(); }\n")
        } else {
            ("", "")
        };
        let alias =
            if p.class.starts_with("template") { "using Arg@ = ArgT@<oth@::T>;\n" } else { "" };
        let includes =
            p.headers.iter().fold(String::new(), |all, h| all + "#include <" + h + ">\n");
        let text = format!(
            "{includes}{}namespace legacy {{\n{}{print} }};\n{alias}{}\n{show}\
             bool right@() {{ Arg@ a, b; a.v = 1; b.v = 2; return {}; }}\n}}\n",
            p.before, p.class, p.free, p.right
        );
        let text = if split { text } else { text.replace(" void print() const;", "") };
        let number = format!("{i:02}");
        files.units.push((unit(i), text.replace('@', &number)));
        writeln!(files.main, "bool right{number}();").unwrap();
        writeln!(calls, "  if (!legacy::right{number}()) {{ puts(\"{}\"); bad = 50; }}", p.name)
            .unwrap();
        if let Some(keep) = p.keep.filter(|_| split) {
            let class = if alias.is_empty() { "Arg@" } else { "ArgT@<oth@::T>" };
            let keep = keep.replace("Arg@", class).replace('@', &number);
            writeln!(files.policy, "stay {keep}").unwrap();
        }
    }
    files.main += "}\nextern \"C\" int puts(const char *);\nint main() {\n  int bad = 7;\n";
    files.main += &(calls + "  return bad;\n}\n");
    files
}

fn unit(i: usize) -> String {
    format!("u{i:02}.cpp")
}

/// Builds `sources` and runs the program: its exit code and what it prints.
fn answer(root: &Path, standard: &str, sources: &[PathBuf], vfs: bool) -> (i32, String) {
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-w").args(sources);
    if vfs {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    let out = clang.arg("-o").arg(root.join("prog")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = proc::program(root.join("prog")).output().unwrap();
    (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
}

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

fn run(tag: &str, standard: &str, programs: &[Program], split: bool) -> Ran {
    run_within("40", tag, standard, programs, split)
}

fn run_within(
    judge_rounds: &str,
    tag: &str,
    standard: &str,
    programs: &[Program],
    split: bool,
) -> Ran {
    let root = test_root(&format!("wp584-operators-{tag}-{standard}"));
    let Files { units, main, policy } = files(programs, split);
    let extra: Vec<_> = units.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let options = ["--judged-control", "-j", "4"];
    let summary =
        run_with_standard(&root, judge_rounds, &main, &policy, &extra, &options, standard);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let before = answer(&root, standard, &sources(&root.join("src"), programs.len()), false);
    assert_eq!(before, (7, String::new()), "{tag}");
    Ran { root, summary, patch }
}

fn sources(dir: &Path, units: usize) -> Vec<PathBuf> {
    let units = (0..units).map(unit).chain(["m.cpp".into()]);
    units.map(|name| dir.join(name)).collect()
}

impl Ran {
    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    /// The rows of each rejected reader as `(reason, kind, file)`, by unit.
    fn rejected(&self, stop: &str) -> BTreeMap<String, BTreeSet<(&str, &str, &str)>> {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some(stop), "{:?}", self.control());
        assert!(stays(&self.summary).is_empty(), "{:?}", self.control());
        assert!(self.patch.is_empty(), "{}", self.patch);
        let readers = rows(self.control().get("unpublished").unwrap(), "readers");
        let row = |r| {
            let evidence = get_field(r, "evidence").unwrap();
            let text = |key| get_str(evidence, key).unwrap_or_default();
            (get_str(r, "reason").unwrap(), text("kind"), text("file"))
        };
        let name = |r| Path::new(get_str(r, "main").unwrap()).file_name().unwrap().to_owned();
        readers
            .iter()
            .map(|r| (name(r).into_string().unwrap(), rows(r, "rows").iter().map(row).collect()))
            .collect()
    }

    /// The units whose acceptance rests on a closed world that is not whole.
    /// The record counts them, and the readers that are not accepted.
    fn provisional(&self) -> (BTreeSet<String>, u64) {
        let last = rows(&self.summary, "rounds").last().unwrap();
        let Some(named) = last.get("publication").unwrap().get("provisional") else {
            return (BTreeSet::new(), 0);
        };
        let name = |r| Path::new(get_str(r, "main").unwrap()).file_name().unwrap().to_owned();
        let readers = rows(named, "readers").iter();
        let readers: BTreeSet<_> = readers.map(|r| name(r).into_string().unwrap()).collect();
        assert_eq!(get_u64(named, "count"), Some(readers.len() as u64));
        (readers, get_u64(named, "tier_not_accepted").unwrap())
    }
}

/// Writes out the files that the first image of a judged run changes.
pub(super) fn judged_image(root: &Path, summary: &Value) -> PathBuf {
    let image = rows(report(summary), "blame")[0].get("overlay").unwrap();
    write_image(root, image.as_str().unwrap())
}

/// Writes out the files that an image changes.
pub(super) fn write_image(root: &Path, overlay: &str) -> PathBuf {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = Digest::from_hex(overlay).unwrap();
    let overlay = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&overlay).unwrap();
    let dir = root.join("image");
    fs::create_dir(&dir).unwrap();
    for file in &overlay.files {
        let path = PathBuf::from(String::from_utf8(file.path.clone()).unwrap());
        let post = store.read_blob(&file.post.content).unwrap().unwrap();
        fs::write(dir.join(path.file_name().unwrap()), post).unwrap();
    }
    dir
}

/// Every reader whose answer changes is rejected by its own row, and Clang
/// gives the image that the run refused the answers that the row stands for.
/// A reader whose answer stays rests on the closed world, which the readers
/// that no longer parse leave open. The run has one judgment, so no unit can
/// stay (WP-636).
fn refused(standard: &str, programs: &[Program]) {
    let ran = run_within("1", "split", standard, programs, true);
    assert_eq!(get_u64(ran.control(), "judgments"), Some(1));
    let same: BTreeSet<_> = (programs.iter().enumerate())
        .filter(|(_, p)| p.row == Pattern { same_answer: true })
        .map(|(i, _)| unit(i))
        .collect();
    let rejected = ran.rejected("budget_exhausted");
    let not_accepted = if same.is_empty() { 0 } else { rejected.len() as u64 };
    assert_eq!(ran.provisional(), (same.clone(), not_accepted), "{standard}");
    let image = judged_image(&ran.root, &ran.summary);
    let mut wrong = String::new();
    for (i, p) in programs.iter().enumerate() {
        if same.contains(&unit(i)) {
            continue;
        }
        let rows = rejected.get(&unit(i)).unwrap_or_else(|| panic!("{} is accepted", p.name));
        let own = |&(reason, kind, _): &(&str, &str, &str)| match p.row {
            Changed => (reason, kind) == ("finding", "DerivedChanged"),
            Pattern { .. } => (reason, kind) == ("finding", "Changed"),
            Diagnostic => reason == "diagnostic",
        };
        assert!(rows.iter().any(own), "{} {standard}: {rows:?}", p.name);
        if p.row == Diagnostic {
            // Take a right answer for it, so that the others can link.
            let mut clang = oracle::oracle().compile();
            clang.arg(format!("-std={standard}")).args(["-w", "-fsyntax-only"]);
            let out = clang.arg(image.join(unit(i))).output().unwrap();
            assert!(!out.status.success(), "{} {standard} builds", p.name);
            let stub = format!("namespace acme {{ bool right{i:02}() {{ return true; }} }}\n");
            fs::write(image.join(unit(i)), stub).unwrap();
        } else {
            writeln!(wrong, "{}", p.name).unwrap();
        }
    }
    // `m.cpp` only calls the programs.
    assert_eq!(rejected.len() + same.len(), programs.len(), "{rejected:?}");
    let answers = answer(&ran.root, standard, &sources(&image, programs.len()), false);
    assert_eq!(answers, (50, wrong), "{standard}");
}

#[test]
fn wp584_a_class_split_from_its_functions_is_refused() {
    let programs = all();
    assert_eq!(programs.len(), 80);
    refused("c++23", &programs);
    // C++20 has the same results. One program keeps watch: `<utility>` is the
    // cheapest of the standard headers here.
    let watch: Vec<_> = programs.into_iter().filter(|p| p.name == "equal-base-pair").collect();
    assert_eq!(watch.len(), 1);
    refused("c++20", &watch);
}

/// The image of the first split is refused. The function that lost its class
/// then stays with it, and that image is published if it is right.
#[test]
fn wp636_a_function_stays_with_the_class_that_it_uses() {
    let mut programs = all();
    programs.retain(|p| p.name == "equal-none-optional" && p.keep.is_none());
    assert_eq!(programs.len(), 1);
    for standard in ["c++20", "c++23"] {
        let ran = run("stays", standard, &programs, true);
        let [(units, reason, readers)] = &stays(&ran.summary)[..] else {
            panic!("{:?}", ran.control())
        };
        assert_eq!((*reason, &readers[..]), ("diagnostic", &["u00.cpp"][..]), "{units:?}");
        let expected = ["legacy::operator==(const legacy::Arg00 &, const legacy::Arg00 &)"];
        assert_eq!(units[..], expected);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"));
        let after = answer(&ran.root, standard, &sources(&ran.root.join("src"), 1), true);
        assert_eq!(after, (7, String::new()), "{standard}: {}", ran.patch);
    }
}

/// The same programs without the member that holds the class back.
fn moves_together(standard: &str, names: &[&str]) {
    let mut programs = all();
    programs.retain(|p| names.contains(&p.name.as_str()));
    assert_eq!(programs.len(), names.len());
    let ran = run("together", standard, &programs, false);
    let c = ran.control();
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{c:?}");
    assert!(rows(c, "unverified").is_empty(), "{c:?}");
    for i in 0..programs.len() {
        assert!(ran.patch.contains(&format!("+++ {}", unit(i))), "{}", ran.patch);
    }
    let after = answer(&ran.root, standard, &sources(&ran.root.join("src"), programs.len()), true);
    assert_eq!(after, (7, String::new()), "{standard}");
}

#[test]
fn wp584_a_class_that_moves_with_its_functions_is_published() {
    let names = [
        "hash-generic",
        "member-operator-base",
        "member-call-generic",
        "equal-base-equal",
        "equal-base-tuple",
        "less-conversion-set",
        "swap-generic",
    ];
    moves_together("c++23", &names);
    // Since C++20 this one meets the limit below.
    moves_together("c++17", &["print-conversion"]);
}

/// A STATED LIMIT, not wanted behaviour. Since C++20 the range forms of
/// `<algorithm>` and `<iterator>` have substitutions that verify cannot
/// account for. Every row is one of these, equal before and after. No other
/// row stands in the way of this image (WP-619). No edit is the cause, so all
/// that the reader reads stays, and nothing is left to publish.
#[test]
fn wp584_limit_a_substitution_in_the_standard_library_is_undecided() {
    let mut programs = all();
    programs.retain(|p| p.name == "print-conversion");
    let run = |rounds: u64, mark: &str| {
        let tag = format!("substitution-{mark}");
        run_within(&rounds.to_string(), &tag, "c++23", &programs, false)
    };
    let then = Then {
        stop: "base_verified",
        stays: &["unaccounted substitution/unaccounted: all that u00.cpp reads: \
            legacy::Arg00; legacy::operator<<(std::basic_ostream<char> &, const legacy::Arg00 &); \
            legacy::right00()"],
        value: 7,
    };
    let ran = first_answer("c++23", &then, |ran: &Ran| (&ran.root, &ran.summary), run);
    let rejected = ran.rejected("budget_exhausted");
    assert_eq!(rejected.keys().collect::<Vec<_>>(), ["u00.cpp"]);
    for (reason, kind, file) in &rejected["u00.cpp"] {
        assert_eq!((*reason, *kind), ("unverified", "DerivedIndeterminate"), "{rejected:?}");
        assert!(!file.ends_with("u00.cpp"), "{rejected:?}");
    }
    let whats: BTreeSet<_> =
        rows(&rows(ran.control().get("unpublished").unwrap(), "readers")[0], "rows")
            .iter()
            .filter_map(|r| get_field(r, "evidence")?.get("pre")?.get("what")?.as_str())
            .flat_map(|what| what.split("; "))
            .collect();
    assert!(whats.contains("unaccounted substitution/unaccounted"), "{whats:?}");
    assert!(whats.iter().all(|w| w.starts_with("unaccounted substitution/")), "{whats:?}");
}
