//! Right programs and their wrong twins. In a right one an operator leaves
//! the lookup of a template and every instantiation keeps its selection; the
//! run publishes it. In its twin one instantiation selected that operator,
//! and in the image, written here by hand, it selects another or none: the
//! run refuses it, by a comparison of that instantiation.
use super::*;

/// The text of a program. `dep/` is read-only and stays in `legacy`. In owned
/// text `$NS` is the namespace that moves, and `$DEP` qualifies a name of
/// `dep/` where the moved text needs it.
type Text = Vec<(&'static str, String)>;

#[derive(Clone)]
pub(super) struct Program {
    files: Text,
    /// Units that are linked and that the database does not have.
    pub(super) absent: &'static [&'static str],
    options: Vec<&'static str>,
    /// g++ rejects the program before the change too.
    pub(super) clang_only: bool,
    /// Clang 22 is asked too, where the host has it.
    pub(super) clang_22: bool,
}

pub(super) fn program<const N: usize>(files: [(&'static str, String); N]) -> Program {
    Program {
        files: files.into(),
        absent: &[],
        options: Vec::new(),
        clang_only: false,
        clang_22: false,
    }
}

impl Program {
    pub(super) fn with(mut self, file: &'static str, text: String) -> Self {
        self.files.retain(|(f, _)| *f != file);
        self.files.push((file, text));
        self
    }

    /// The dependency already opens the destination namespace, and every
    /// reader reads that: the usual case in a large code base.
    fn opened(self) -> Self {
        let (_, own) = self.files.iter().find(|(f, _)| *f == "own.h").unwrap();
        let own = own.replacen("#pragma once\n", "#pragma once\n#include \"dep/acme.h\"\n", 1);
        self.with("own.h", own).with(
            "dep/acme.h",
            "#pragma once\nnamespace acme { struct dep_only { int d = 0; }; }\n".to_owned(),
        )
    }

    /// What the values of the program are taken with. The last is Clang 22.
    fn compilers(&self) -> Vec<Command> {
        let mut all = compilers();
        if self.clang_only {
            all.truncate(1);
        }
        if self.clang_22 {
            all.extend(clang22().as_ref().map(with_linker));
        }
        all
    }

    fn units(&self) -> Vec<&'static str> {
        let units = self.files.iter().map(|(f, _)| *f);
        units.filter(|f| f.split_once(".cpp").is_some()).collect()
    }

    /// Writes the program before the change, or with everything owned moved.
    fn write(&self, tree: &Path, moved: bool) {
        let (ns, dep) = if moved { ("acme", "::legacy::") } else { ("legacy", "") };
        for (file, text) in &self.files {
            let at = tree.join(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text.replace("$NS", ns).replace("$DEP", dep)).unwrap();
        }
    }

    /// What the program returns with everything owned moved by hand.
    pub(super) fn moved(&self, name: &str, standard: &str) -> Vec<i32> {
        let root = test_root(&format!("template-lookups-hand-{name}-{standard}"));
        let tree = root.join("src");
        fs::create_dir_all(&tree).unwrap();
        self.write(&tree, true);
        values_by(&root, &tree, &self.units(), standard, self.compilers())
    }

    /// [`Self::run_in`] with the engine.
    pub(super) fn run(
        &self,
        name: &str,
        standard: &str,
        options: &[&str],
    ) -> (i32, String, Option<Ran>) {
        self.run_in(name, standard, &[ENGINE, options].concat())
    }

    /// The run: its exit code, what it says on the standard error, and what
    /// [`migrate`] gives where there is a summary. `options` name the mode.
    fn run_in(&self, name: &str, standard: &str, options: &[&str]) -> (i32, String, Option<Ran>) {
        let root = test_root(&format!("template-lookups-{name}-{standard}{}", options.concat()));
        self.run_at(&root, standard, options)
    }

    /// The same in `root`, with the store that an earlier run left there.
    pub(super) fn run_at(
        &self,
        root: &Path,
        standard: &str,
        options: &[&str],
    ) -> (i32, String, Option<Ran>) {
        let src = root.join("src");
        fs::create_dir_all(src.join("dep")).unwrap();
        self.write(&src, false);
        let units = self.units();
        let listed: Vec<_> = units.iter().copied().filter(|u| !self.absent.contains(u)).collect();
        let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &listed, standard);
        fs::write(root.join("policy"), "").unwrap();
        let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
        args.extend(os(&["--judge-rounds", "40"]));
        args.extend(os(options));
        for option in &self.options {
            args.push(option.replace("$SRC", src.to_str().unwrap()).into());
        }
        for (flag, path) in [
            ("--policy", root.join("policy")),
            ("--db", db),
            ("--owned", src.clone()),
            ("--readonly", src.join("dep")),
            ("--store", root.join("store")),
            ("--summary", root.join("summary.json")),
            ("--patch", root.join("final.patch")),
            ("--vfs", root.join("vfs.json")),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
        let summary = fs::read(root.join("summary.json")).ok();
        let ran = summary.map(|summary| {
            let before = if code == 0 {
                values_by(root, &src, &units, standard, self.compilers())
            } else {
                vec![]
            };
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let after = (!patch.is_empty()).then(|| {
                let image = root.join("image");
                image_tree(&src, &root.join("vfs.json"), &image);
                values_by(root, &image, &units, standard, self.compilers())
            });
            Ran { summary: json::parse(&summary).unwrap(), stdout, patch, before, after }
        });
        (code, stderr, ran)
    }

    pub(super) fn ran(&self, name: &str, standard: &str, options: &[&str]) -> Ran {
        self.ran_in(name, standard, &[ENGINE, options].concat())
    }

    pub(super) fn ran_in(&self, name: &str, standard: &str, options: &[&str]) -> Ran {
        let (code, stderr, ran) = self.run_in(name, standard, options);
        assert_eq!(code, 0, "{name} {standard}: {stderr}");
        ran.unwrap()
    }
}

/// `m.cpp`, whose program returns what `body` returns.
pub(super) fn main(body: &str) -> (&'static str, String) {
    let text = format!(
        "#include \"own.h\"\nnamespace $NS {{ int run() {{ {body} }} }}\n\
         int main() {{ return $NS::run(); }}\n"
    );
    ("m.cpp", text)
}

pub(super) const HEAD: &str = "#pragma once\n";
const OSTREAM: &str = "struct os { int n = 0; };
inline os &operator<<(os &o, int v) { o.n += v; return o; }
";

/// `lost` leaves the lookup of `template`; `other` stays with the argument.
pub(super) struct Form<'a> {
    pub(super) other: &'a str,
    pub(super) lost: &'a str,
    pub(super) template: &'a str,
    /// The call, with `$DEP` before the names of the template.
    pub(super) call: &'a str,
}

impl Form<'_> {
    pub(super) fn other(&self) -> String {
        format!("{HEAD}namespace other {{ struct W {{ int w = 1; }}; {} }}\n", self.other)
    }

    /// The template is owned and moves; the operator is the dependency's.
    pub(super) fn owned(&self) -> Program {
        let Self { lost, template, call, .. } = self;
        program([
            main(&format!("return {};", call.replace("$DEP", ""))),
            ("own.h", format!("{HEAD}#include \"dep/op.h\"\nnamespace $NS {{\n{template}}}\n")),
            ("dep/op.h", format!("{}namespace legacy {{ {lost} }}\n", self.other())),
        ])
    }

    /// The template is the dependency's; the operator is owned and moves.
    pub(super) fn read_only(&self) -> Program {
        let Self { lost, template, call, .. } = self;
        let own = format!(
            "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{ {lost} }}\n#include \"dep/t.h\"\n"
        );
        program([
            main(&format!("return {call};")),
            ("own.h", own),
            ("dep/other.h", self.other()),
            ("dep/t.h", format!("{HEAD}namespace legacy {{\n{template}}}\n")),
        ])
    }
}

pub(super) const ELEVEN: &str = "inline int operator%(other::W, int) { return 11; }";
pub(super) const FIVE: &str = "template <class T> int operator%(W, T) { return 5; }";
const NARROW: &str = "template <class T> char operator%(W, T) noexcept { return 5; }";
/// Calls the operator.
pub(super) const CALLS: Form<'_> = Form {
    other: FIVE,
    lost: ELEVEN,
    template: "template <class T> int pick(T t) { return t % 1; }\n",
    call: "$DEPpick(other::W())",
};
/// Forms in which no call of the operator is left in the instantiation: it
/// decides something else. Each with its first standard.
pub(super) const DECIDES: [(&str, &str, Form<'_>); 6] = [
    (
        "overload",
        "c++17",
        Form {
            other: "",
            lost: ELEVEN,
            template: "template <class T> auto pick(T t, int) -> decltype(t % 1, 11) { return 11; }
template <class T> int pick(T, long) { return 5; }
",
            call: "$DEPpick(other::W(), 0)",
        },
    ),
    (
        "specialization",
        "c++17",
        Form {
            other: "",
            lost: ELEVEN,
            template: "template <class T, class = void> struct has { static constexpr int v = 5; };
template <class T> struct has<T, decltype(void(T() % 1))> { static constexpr int v = 11; };
",
            call: "$DEPhas<other::W>::v",
        },
    ),
    (
        "concept",
        "c++20",
        Form {
            other: "",
            lost: ELEVEN,
            template: "template <class T> concept Mod = requires(T t) { t % 1; };
template <class T> int pick(T) { if constexpr (Mod<T>) return 11; else return 5; }
",
            call: "$DEPpick(other::W())",
        },
    ),
    (
        "requires",
        "c++20",
        Form {
            other: "",
            lost: ELEVEN,
            template: "template <class T> int pick(T) { return requires(T t) { t % 1; } ? 11 : 5; }\n",
            call: "$DEPpick(other::W())",
        },
    ),
    (
        "noexcept",
        "c++17",
        Form {
            other: NARROW,
            lost: ELEVEN,
            template: "template <class T> int pick(T t) { return noexcept(t % 1) ? 5 : 11; }\n",
            call: "$DEPpick(other::W())",
        },
    ),
    (
        "sizeof",
        "c++17",
        Form {
            other: NARROW,
            lost: ELEVEN,
            template: "template <class T> int pick(T t) { return sizeof(t % 1) == 4 ? 11 : 5; }\n",
            call: "$DEPpick(other::W())",
        },
    ),
];

/// A read-only `show` calls the owned `<<` of a type of another namespace,
/// which its lookup alone finds.
fn shows(body: &str) -> Program {
    program([
        main(body),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/os.h\"\n#include \"dep/other.h\"\nnamespace $NS {{
inline $DEPos &operator<<($DEPos &o, const other::W &) {{ o.n += 11; return o; }}
}}\n#include \"dep/show.h\"\n"
            ),
        ),
        ("dep/os.h", format!("{HEAD}namespace legacy {{\n{OSTREAM}}}\n")),
        ("dep/show.h", SHOW.to_owned()),
        (
            "dep/other.h",
            format!(
                "{HEAD}namespace other {{
struct W {{ int w = 1; }};
template <class O> O &operator<<(O &o, const W &) {{ o.n += 5; return o; }}
}}\n"
            ),
        ),
    ])
}

const SHOW: &str = "#pragma once
#include \"os.h\"
namespace legacy { template <class T> os &show(os &o, const T &t) { return o << t; } }
";
const SHOWN: &str = "$DEPos o; $DEPshow(o, other::W()); return o.n;";
/// Nothing of the header is instantiated.
pub(super) const THREE: &str = "struct K { int k = 3; }; return K().k;";

/// A read-only template writes the text of an owned macro, which names what
/// moves, into a string and passes it on.
fn writes(body: &str) -> Program {
    program([
        main(body),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/rep.h\"\nnamespace $NS {{
struct S {{ const char *p; S(const char *q) : p(q) {{}} }};
}}
template <class T> int digit($NS::S s) {{ return s.p[0] - '0'; }}
#define CALL digit<int>($NS::S(\"5\"))
#include \"dep/put.h\"\n"
            ),
        ),
        (
            "dep/rep.h",
            format!(
                "{HEAD}inline int rep(const char *, int x) {{ return x; }}
#define ONE(x) rep(#x, T(x))
#define TWO(x) ONE(x)
namespace other {{
struct Q {{ int n; Q(int k) : n(k) {{}} }};
template <unsigned long N> int rep(const char (&)[N], Q) {{ return N; }}
}}\n"
            ),
        ),
        (
            "dep/put.h",
            format!(
                "{HEAD}namespace legacy {{ template <class T> int put() {{ return TWO(CALL); }} }}\n"
            ),
        ),
    ])
}

const NE: &str = "inline bool operator!=(It a, It b) { return a.p != b.p; }\n";
const INC: &str = "inline It &operator++(It &a) { ++a.p; return a; }\n";
const DEREF: &str = "inline int operator*(It a) { return *a.p; }\n";

/// The sum of a range, 7, by a range-for over `other::It`, whose operators
/// are `operators`.
fn range(operators: &[&str]) -> String {
    format!(
        "struct It {{ const int *p; }}; struct Any {{ It i; Any(It x) : i(x) {{}} }};
{}struct R {{
  int a[3] = {{1, 2, 4}};
  It begin() const {{ return {{a}}; }}
  It end() const {{ return {{a + 3}}; }}
}};
",
        operators.concat()
    )
}

/// The templates that have the loop, each with its call: a class template, a
/// generic lambda in one, and a generic lambda in no template.
pub(super) const LOOPS: [(&str, &str, &str); 3] = [
    (
        "class",
        "template <class T> struct Sum { static int of(const T &r) {
  int s = 0; for (int v : r) s += v; return s; } };
",
        "$DEPSum<other::R>::of(other::R())",
    ),
    (
        "lambda-in-class",
        "template <class T> struct Sum { static int of(const T &r) {
  return [](const auto &q) { int s = 0; for (int v : q) s += v; return s; }(r); } };
",
        "$DEPSum<other::R>::of(other::R())",
    ),
    (
        "lambda",
        "inline constexpr auto sum = [](const auto &q) {
  int s = 0; for (int v : q) s += v; return s; };
",
        "$DEPsum(other::R())",
    ),
];

/// The loop finds the operators of the global namespace, and after the move
/// those of `acme`, which hide them. It uses the range's own.
fn hides() -> Program {
    let own = |template: &str| {
        ("own.h", format!("{HEAD}#include \"dep/op.h\"\nnamespace $NS {{\n{template}}}\n"))
    };
    program([
        main("return pick(other::R());"),
        own(
            "template <class T> int pick(const T &r) { int s = 0; for (int v : r) s += v; return s; }\n",
        ),
        (
            "dep/op.h",
            format!(
                "{HEAD}namespace other {{
struct It {{
  const int *p;
  bool operator!=(It b) const {{ return p != b.p; }}
  It &operator++() {{ ++p; return *this; }}
  int operator*() const {{ return *p; }}
}};
struct R {{
  int a[3] = {{1, 2, 4}};
  It begin() const {{ return {{a}}; }}
  It end() const {{ return {{a + 3}}; }}
}};
struct W {{}};
}}
inline bool operator!=(other::W, other::W) {{ return false; }}
inline other::W &operator++(other::W &w) {{ return w; }}
inline int operator*(other::W) {{ return 0; }}
namespace acme {{
inline bool operator!=(other::R, other::R) {{ return false; }}
inline other::R &operator++(other::R &r) {{ return r; }}
inline int operator*(other::R) {{ return 0; }}
}}\n"
            ),
        ),
    ])
}

/// Right programs, and what each returns.
fn right() -> Vec<(&'static str, i32, Program)> {
    let ostream = || ("dep/os.h", format!("{HEAD}namespace legacy {{\n{OSTREAM}}}\n"));
    let value = |last: &str| {
        let text = format!(
            "{HEAD}#include \"dep/os.h\"\nnamespace $NS {{\nstruct Value {{ int v = 2; }};
inline $DEPos &operator<<($DEPos &o, const Value &x) {{ o.n += 10 * x.v; return o; }}
}}\n#include \"dep/{last}\"\n"
        );
        ("own.h", text)
    };
    let own = |template: &str| {
        ("own.h", format!("{HEAD}#include \"dep/op.h\"\nnamespace $NS {{\n{template}}}\n"))
    };
    let mover = program([
        main("$DEPos o; o << Value() << 1; return o.n + $DEPBits<unsigned, 3>::Sign;"),
        value("bits.h"),
        ostream(),
        (
            "dep/bits.h",
            format!(
                "{HEAD}namespace legacy {{
template <class T, int B> struct Bits {{ static constexpr T Sign = T(1) << (B - 1); }};
}}\n"
            ),
        ),
    ]);
    let by_argument = program([
        main("$DEPos o; show(o, Value()); return o.n;"),
        value("show.h"),
        ostream(),
        ("dep/show.h", SHOW.to_owned()),
    ]);
    let stayer = program([
        main("$DEPos o; return P::put(o);"),
        own("template <class T> struct Mixin { static int put($DEPos &o) { o << T::name(); return o.n; } };
struct P : Mixin<P> { static int name() { return 7; } };
"),
        ("dep/op.h", format!("{HEAD}namespace legacy {{\n{OSTREAM}}}\n")),
    ]);
    let address = program([
        main("F f; Callee c(&f); return c.k;"),
        own("struct Callee {
  int k;
  template <class T, class U = decltype(&T::type)> Callee(T *p) : k(p->type()) {}
};
struct F { int type() { return 9; } };
"),
        (
            "dep/op.h",
            format!(
                "{HEAD}namespace legacy {{
template <class E, class = decltype(E::mark)> E operator&(E a, E b) {{ return (E)((int)a & (int)b); }}
}}\n"
            ),
        ),
    ]);
    // The loop loses operators of another type, and has its own by the argument.
    let all = range(&[NE, INC, DEREF]);
    let others = "struct Z {}; inline bool operator!=(Z, Z) { return false; }
inline Z operator*(Z) { return Z(); } inline Z operator++(Z) { return Z(); }";
    let loops = LOOPS.map(|(_, template, call)| Form { other: &all, lost: others, template, call });
    // `begin` is no operator: the argument of the range's type finds it.
    let begin = program([
        main("return Sum<other::R<Tag>>::of(other::R<Tag>());"),
        own(&format!("struct Tag {{}};\n{}", LOOPS[0].1)),
        (
            "dep/op.h",
            format!(
                "{HEAD}namespace other {{
template <class T> struct R {{ int a[3] = {{1, 2, 4}}; }};
template <class T> const int *end(const R<T> &r) {{ return r.a + 3; }}
template <class T> const int *begin(const R<T> &r) {{ return r.a; }}
}}
namespace legacy {{ struct Z {{}}; inline bool operator!=(Z, Z) {{ return false; }} }}\n"
            ),
        ),
    ]);
    vec![
        ("range-for-hides-the-operators-around-it", 7, hides()),
        ("range-for-class", 7, loops[0].owned()),
        ("range-for-class-read-only", 7, loops[0].read_only()),
        ("range-for-lambda-in-class", 7, loops[1].owned()),
        ("range-for-lambda-in-class-read-only", 7, loops[1].read_only()),
        ("range-for-lambda", 7, loops[2].owned()),
        ("range-for-lambda-read-only", 7, loops[2].read_only()),
        ("range-for-begin-of-the-argument", 7, begin),
        ("range-for-not-instantiated", 3, loops[0].owned().with("m.cpp", main(THREE).1)),
        ("read-only-loses-an-owned-operator", 25, mover),
        ("found-by-the-argument", 20, by_argument),
        ("owned-loses-an-operator-of-the-dependency", 7, stayer),
        ("owned-takes-an-address", 9, address),
        ("read-only-not-instantiated", 3, shows(THREE)),
        ("owned-not-instantiated", 3, CALLS.owned().with("m.cpp", main(THREE).1)),
        ("owned-gains-not-instantiated", 3, gains().with("m.cpp", main(THREE).1)),
    ]
}

/// The operator of the dependency is in the destination namespace: the
/// template finds it after the move.
fn gains() -> Program {
    let program = CALLS.owned();
    let (_, op) = program.files.iter().find(|(f, _)| *f == "dep/op.h").unwrap();
    let op = op.replace("namespace legacy", "namespace acme");
    program.with("dep/op.h", op)
}

/// The definition is accepted: each instantiation is compared, and there is
/// none that the run does not read.
#[test]
fn wp730_a_template_that_loses_operators_moves_when_its_instantiations_keep_theirs() {
    for (name, value, program) in right() {
        for standard in STANDARDS {
            program.ran(name, standard, &[]).publishes(value);
            let opened = format!("{name}-opened");
            program.clone().opened().ran(&opened, standard, &[]).publishes(value);
        }
    }
}

/// The ordinary mode publishes beside readers that verify cannot decide, so no
/// definition rests on its instantiations there. The engine publishes these
/// right programs, of which one loses an operator and one gains it; the
/// ordinary mode refuses them, by the lookup alone.
#[test]
fn wp730_the_ordinary_mode_refuses_a_lookup_that_its_instantiations_do_not_use() {
    let call = main("return $DEPpick(5) + 5;").1;
    for (name, program) in [("ordinary-lost", CALLS.read_only()), ("ordinary-gained", gains())] {
        let program = program.with("m.cpp", call.clone());
        for standard in STANDARDS {
            program.ran(name, standard, &[]).publishes(5);
            program.ran_in(name, standard, &[]).refused_by_the_lookup(5);
        }
    }
}

#[test]
fn wp730_an_instantiation_that_selects_another_operator_is_refused() {
    let call = &["finding/Changed", "finding/DerivedChanged"][..];
    let mut twins = vec![
        ("read-only".to_owned(), "c++17", (11, 5), shows(SHOWN), call),
        ("read-only-opened".to_owned(), "c++17", (11, 5), shows(SHOWN).opened(), call),
        ("owned".to_owned(), "c++17", (11, 5), CALLS.owned(), call),
        ("owned-opened".to_owned(), "c++17", (11, 5), CALLS.owned().opened(), call),
        ("gained".to_owned(), "c++17", (5, 11), gains(), call),
        // The length of the string.
        ("written".to_owned(), "c++17", (27, 25), writes("return $DEPput<other::Q>();"), call),
    ];
    for (name, first, form) in &DECIDES {
        // The call of `pick` in `m.cpp` changes also where `pick` moves.
        let [owned, read_only]: [&[&str]; 2] = match *name {
            "overload" => [&["binding/", "finding/Changed", "finding/DerivedChanged"], call],
            "specialization" => [&["finding/DerivedChanged"]; 2],
            _ => [call; 2],
        };
        twins.push((format!("{name}-owned"), first, (11, 5), form.owned(), owned));
        twins.push((format!("{name}-read-only"), first, (11, 5), form.read_only(), read_only));
    }
    for (name, first, (before, after), program, rows) in &twins {
        for standard in STANDARDS.into_iter().filter(|s| s >= first) {
            let ran = program.ran(name, standard, &[]);
            // An owned template stays, and its caller moves without it (of the
            // overloads, the other template does). Where the template is
            // read-only the refusal names no unit, or the caller alone, and
            // everything stays.
            match (name.strip_suffix("-owned").unwrap_or(name), name.ends_with("-read-only")) {
                ("read-only" | "read-only-opened" | "written", _) | (_, true) => ran.rejects(),
                ("specialization", _) => ran.goes_on(&[("legacy::has", "finding")]),
                ("concept", _) => {
                    ran.goes_on(&[("legacy::Mod", "finding"), ("legacy::pick", "finding")]);
                }
                ("overload", _) => {
                    ran.goes_on(&[("legacy::pick", "finding"), ("legacy::run()", "finding")]);
                }
                _ => ran.goes_on(&[("legacy::pick", "finding")]),
            }
            assert!(ran.before.iter().all(|v| v == before), "{name}: {:?}", ran.before);
            let moved = program.moved(name, standard);
            assert!(moved.iter().all(|v| v == after), "{name}: {moved:?}");
            let rows = rows.iter().map(ToString::to_string).collect();
            assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
        }
    }
}

/// The operators of a range-for of which one leaves: its name, the oldest
/// standard, the sum without it (7 before), its text, and what is left beside
/// `other::It`, where a worse one takes its place.
pub(super) fn leaving() -> [(&'static str, &'static str, i32, &'static str, String); 4] {
    let ne = "inline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }\n";
    let inc = "struct Ref { It &i; Ref(It &x) : i(x) {} };
inline void operator++(Ref a) { a.i.p = a.i.p + 1 + (*a.i.p == 1); }\n";
    let deref = "inline int operator*(Any a) { return *a.i.p + 1; }\n";
    let first = "inline bool operator!=(other::It a, other::It b) { return a.p != b.p; }";
    let equal = "inline bool operator==(other::It a, other::It b) { return a.p == b.p; }";
    let next = "inline other::It &operator++(other::It &a) { ++a.p; return a; }";
    let value = "inline int operator*(other::It a) { return *a.p; }";
    [
        ("ne", "c++17", 3, first, range(&[ne, INC, DEREF])),
        // `a != b` as `!(a == b)`.
        ("eq", "c++20", 3, equal, range(&[ne, INC, DEREF])),
        ("inc", "c++17", 5, next, range(&[NE, inc, DEREF])),
        ("deref", "c++17", 10, value, range(&[NE, INC, deref])),
    ]
}

/// A range-for has no token for its operators. Each program loses the one
/// that its loop selects, and a worse one, `other`'s, is left. In a class
/// template g++ alone looks in the definition, as the standard says. There
/// Clang selects `other`'s from the start, so g++ is the one that decides.
/// For the owned lambda in no template, see
/// `wp730_a_range_for_in_an_owned_lambda_changes_with_its_caller_known_wrong`.
#[test]
fn wp730_a_range_for_that_selects_another_operator_is_refused() {
    for (operator, from, after, lost, other) in &leaving() {
        for (kind, template, call) in LOOPS {
            let form = Form { other, lost, template, call };
            let mut programs = vec![];
            if kind != "lambda" {
                programs.push(("owned", form.owned()));
            }
            if kind != "lambda-in-class" {
                programs.push(("read-only", form.read_only()));
            }
            for (owner, program) in &programs {
                for standard in STANDARDS.into_iter().filter(|s| s >= from) {
                    let name = format!("for-{operator}-{kind}-{owner}");
                    let ran = program.ran(&name, standard, &[]);
                    match *owner {
                        "owned" => ran.goes_on(&[("legacy::Sum", "finding")]),
                        _ => ran.rejects(),
                    }
                    let clang = if kind == "lambda" { 7 } else { *after };
                    assert_eq!(ran.before, [clang, 7][..ran.before.len()], "{name} {standard}");
                    // Clang looks from the caller of a generic lambda, which
                    // moves with an owned operator.
                    let moved = program.moved(&name, standard);
                    let with = if kind == "lambda" { 7 } else { *after };
                    assert_eq!(moved, [with, *after][..moved.len()], "{name} {standard}");
                    let rows = ["finding/Changed", "finding/DerivedChanged"];
                    let rows = rows.map(ToOwned::to_owned).into();
                    assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
                }
            }
        }
    }
}

/// A string that a macro of a read-only file makes of an owned macro is
/// compared as it is where a template with it is instantiated (KNOWN LIMIT:
/// the program is right). The closed world never decides about one: each mode
/// ends as it did before the rule for template lookups.
#[test]
fn wp730_a_string_of_a_read_only_template_is_compared_as_it_is_known_limit() {
    for standard in STANDARDS {
        let ran = writes("return $DEPput<int>();").ran("written-equal", standard, &[]);
        ran.rejects();
        assert_eq!(ran.before, vec![5; ran.before.len()]);
        let rows = BTreeSet::from(["finding/Changed".to_owned()]);
        assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{standard}");
        writes(THREE).ran("written-unused", standard, &[]).publishes(3);
    }
}

const FAR: &str = "int far();
namespace legacy { struct K { int k = 0; }; int run() { return far() + K().k; } }
int main() { return legacy::run(); }
";
const SHOWS_FAR: &str = "#include \"own.h\"
int far() { legacy::os o; legacy::show(o, other::W()); return o.n; }
";

/// The wrong instantiation is in `unit`, and not in `m.cpp`.
fn apart(unit: &'static str, text: &str) -> Program {
    shows(SHOWN).with("m.cpp", format!("#include \"own.h\"\n{FAR}")).with(unit, text.to_owned())
}

/// The unit that instantiates the template is in the database: refused. The
/// other unit then moves without the operator that this one reads.
#[test]
fn wp730_an_instantiation_in_another_command_is_compared() {
    for standard in STANDARDS {
        let ran = apart("w.cpp", SHOWS_FAR).ran("seen", standard, &[]);
        ran.goes_on(&[("legacy::operator<<(legacy::os &, const other::W &)", "inputs")]);
        assert_eq!(ran.before, vec![11; ran.before.len()]);
        let rows = ["finding/Changed", "finding/DerivedChanged"].map(ToOwned::to_owned).into();
        assert_eq!(ran.refusing(), [("w.cpp".to_owned(), rows)]);
    }
}

/// The closed world says that the database has every unit. One that is linked
/// and not listed changes (11 to 5), and the run cannot know it. With
/// `--open-world` the lookup itself is the reason, and nothing is published.
#[test]
fn wp730_a_unit_outside_the_database_changes_in_the_closed_world_only_known_limit() {
    let read_only = Program { absent: &["../far/w.cpp"], ..apart("../far/w.cpp", SHOWS_FAR) };
    // An owned template of the global namespace is what the unit calls.
    let own = CALLS.owned();
    let (_, header) = own.files.iter().find(|(f, _)| *f == "own.h").unwrap();
    let header = format!("{header}template <class T> int call(T t) {{ return $NS::pick(t); }}\n");
    let owned = own.with("own.h", header).with("m.cpp", format!("#include \"own.h\"\n{FAR}")).with(
        "../far/w.cpp",
        "#include \"own.h\"\nint far() { return call(other::W()); }\n".into(),
    );
    let owned = Program { absent: &["../far/w.cpp"], ..owned };
    for (name, program) in [("absent-read-only", read_only), ("absent-owned", owned)] {
        for standard in STANDARDS {
            let ran = program.ran(name, standard, &[]);
            assert_eq!(ran.stop(), "refusal_free");
            assert_eq!(ran.before, vec![11; ran.before.len()]);
            assert_eq!(ran.after, Some(vec![5; ran.before.len()]), "{}", ran.patch);
            let ran = program.ran(name, standard, &["--open-world"]);
            match name {
                // The owned template stays, and no edit is left for its caller.
                "absent-owned" => ran.has_no_patch("gate_rejected"),
                _ => ran.rejects(),
            }
            assert_eq!(
                ran.refusing(),
                [("m.cpp".to_owned(), BTreeSet::from(["finding/Changed".to_owned()]))]
            );
        }
    }
}

/// KNOWN LIMIT: the unit is an owned file that `--unobserved` names. It changes
/// (11 to 5) as any unit outside the run. The world stays closed, and the run
/// says beside it that the file is not covered.
#[test]
fn wp730_an_owned_unit_named_unobserved_changes_and_is_said_not_to_be_covered_known_limit() {
    let absent = Program { absent: &["w.cpp"], ..apart("w.cpp", SHOWS_FAR) };
    let named = Program { options: vec!["--unobserved", "$SRC/w.cpp"], ..absent };
    for standard in STANDARDS {
        let ran = named.ran("named-unobserved", standard, &[]);
        assert_eq!(ran.stop(), "refusal_free");
        assert_eq!(ran.before, vec![11; ran.before.len()]);
        assert_eq!(ran.after, Some(vec![5; ran.before.len()]), "{}", ran.patch);
        assert_eq!(get_str(&ran.summary, "world"), Some("closed"));
        let said = ran.summary.get("world_not_covered").unwrap();
        assert_eq!(get_u64(said, "count"), Some(1));
        let first = get_str(said, "first").unwrap();
        assert!(first.ends_with("/w.cpp"), "{first}");
        let line = ran.stdout.lines().find(|l| l.starts_with("world: ")).unwrap();
        assert_eq!(
            line,
            format!(
                "world: closed; 1 owned file(s) named by --unobserved not covered, can change, the first {first}"
            )
        );
        let ran = named.ran("named-unobserved", standard, &["--open-world"]);
        ran.rejects();
        assert!(ran.stdout.contains("world: open; 1 owned file(s) named by"), "{}", ran.stdout);
    }
}

/// The same unit is an owned file, or does not parse before the change: the
/// run does not start.
#[test]
fn wp730_an_owned_or_unreadable_unit_with_the_instantiation_stops_the_run() {
    let absent = Program { absent: &["w.cpp"], ..apart("w.cpp", SHOWS_FAR) };
    let unparsed = apart("w.cpp", &format!("#include \"late.h\"\n{SHOWS_FAR}"));
    for standard in STANDARDS {
        let (code, stderr, ran) = absent.run("owned-unlisted", standard, &[]);
        assert_eq!(code, 2, "{stderr}");
        assert!(ran.is_none());
        assert!(stderr.contains("closure_gap: 1 owned file(s) read by no unit"), "{stderr}");
        let (code, stderr, ran) = unparsed.run("unparsed", standard, &[]);
        assert_eq!(code, 1, "{stderr}");
        ran.unwrap().withholds("fold_error");
    }
}

/// A header that the build writes skips a group by its own macro. Its group
/// is read as it is, as text of the build or as a read-only file.
#[test]
fn wp730_a_configuration_header_that_skips_a_group_does_not_stop_the_change() {
    let config = "#pragma once
#define CHECKS 0
#if CHECKS
extern int enabled;
#else
extern int disabled;
#endif
";
    let header = |config: &str| {
        format!(
            "{HEAD}#include \"{config}\"\nnamespace legacy {{ inline int dep() {{ return 1; }} }}\n"
        )
    };
    let files = |at, config_h| {
        program([
            main("return two();"),
            (
                "own.h",
                format!(
                    "{HEAD}#include \"dep/x.h\"\nnamespace $NS {{ inline int two() {{ return $DEPdep() + 1; }} }}\n"
                ),
            ),
            ("dep/x.h", header(config_h)),
            (at, config.to_owned()),
        ])
    };
    let mut rebuilt = files("gen/cfg.h", "../gen/cfg.h");
    rebuilt.options = vec!["--rebuilt", "$SRC/gen"];
    let read_only = files("dep/cfg/cfg.h", "cfg/cfg.h");
    for standard in STANDARDS {
        rebuilt.ran("config-rebuilt", standard, &[]).publishes(2);
        read_only.ran("config-read-only", standard, &[]).publishes(2);
    }
}

/// What the run says of the templates whose lookups changed: how many the
/// comparison covers, and each lookup that no instantiation of the run uses,
/// with what it lost and gained.
#[test]
fn wp730_the_run_names_the_lookups_that_no_instantiation_uses() {
    const LOST: &str = "legacy::operator<<(legacy::os &, const other::W &) at $SRC/own.h:5";
    const OWNED: &str = "legacy::operator%(other::W, int) at $SRC/dep/op.h:3";
    const GAINED: &str = "acme::operator%(other::W, int) at $SRC/dep/op.h:3";
    const SHOW: &str = "template <class> legacy::os & legacy::show(legacy::os &, \
                        const type-parameter-0-0 &)";
    const PICK: &str = "template <class> int legacy::pick(type-parameter-0-0)";
    const SUM: &str = "legacy::Sum::of(const type-parameter-0-0 &)";
    /// The names that one lookup lost, and those that it gained.
    type Site = (&'static [&'static str], &'static [&'static str]);
    let of_loop: [Site; 3] = [
        (&["legacy::operator!=(legacy::Z, legacy::Z) at $SRC/dep/op.h:12"], &[]),
        (&["legacy::operator++(legacy::Z) at $SRC/dep/op.h:13"], &[]),
        (&["legacy::operator*(legacy::Z) at $SRC/dep/op.h:13"], &[]),
    ];
    for (name, _, program) in right() {
        let (file, line, entity, open): (_, _, _, &[Site]) = match name {
            "read-only-not-instantiated" => ("dep/show.h", 3, SHOW, &[(&[LOST], &[])]),
            "owned-not-instantiated" => ("own.h", 4, PICK, &[(&[OWNED], &[])]),
            "owned-gains-not-instantiated" => ("own.h", 4, PICK, &[(&[], &[GAINED])]),
            "range-for-not-instantiated" => ("own.h", 5, SUM, &of_loop),
            _ => ("", 0, "", &[]),
        };
        // The lambda's operator is a template of its own.
        let compared = match name {
            _ if !open.is_empty() => 0,
            "range-for-lambda-in-class" | "range-for-lambda-in-class-read-only" => 2,
            _ => 1,
        };
        let tag = format!("said-{name}");
        let ran = program.ran(&tag, "c++23", &[]);
        let said: Vec<_> = (ran.stdout.lines())
            .skip_while(|l| !l.starts_with("template lookups"))
            .take_while(|l| !l.starts_with("judged control"))
            .collect();
        let listed = ran.summary.get("template_lookups").unwrap();
        let rows = rows(listed, "declared_only");
        assert_eq!(get_u64(listed, "compared"), Some(compared), "{name}");
        assert_eq!(rows.len(), open.len(), "{name}: {rows:?}");
        let mut want =
            vec![format!("template lookups: {compared} accepted by compared instantiations")];
        if !open.is_empty() {
            want[0] +=
                ", 1 with a lookup that no instantiation uses (they rest on the closed world)";
        }
        for (row, (lost, gained)) in rows.iter().zip(open) {
            let at = get_str(row, "file").unwrap();
            let src = at.strip_suffix(file).unwrap().trim_end_matches('/');
            assert_eq!(get_u64(row, "line"), Some(line), "{name}");
            assert_eq!(get_str(row, "entity"), Some(entity));
            let mut text = format!("  {at}:{line}: {entity}");
            for (member, words, names) in
                [("lost", "no longer finds", lost), ("gained", "now finds", gained)]
            {
                let names: Vec<_> = names.iter().map(|n| n.replace("$SRC", src)).collect();
                let found = row.get(member).unwrap();
                assert_eq!(get_u64(found, "more"), Some(0));
                let found = found.get("names").unwrap().as_array().unwrap().iter();
                assert_eq!(found.map(|n| n.as_str().unwrap()).collect::<Vec<_>>(), names);
                if !names.is_empty() {
                    text = format!("{text}; {words} {}", names.join(", "));
                }
            }
            want.push(text);
        }
        assert_eq!(said, want, "{name}");
    }
}

/// A lookup that is spelled in a file that the template's own includes has no
/// line: one of `own.h` would be another text. C++23.
#[test]
fn wp730_a_lookup_in_an_included_body_is_listed_without_a_line() {
    let program = program([
        main(THREE),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/op.h\"\nnamespace $NS {{
template <class T> int put($DEPos &o) {{
#include \"body.inc\"
}}
}}\n"
            ),
        ),
        ("body.inc", "\n\n\no << T::name(); return o.n;\n".to_owned()),
        ("dep/op.h", format!("{HEAD}namespace legacy {{\n{OSTREAM}}}\n")),
    ]);
    let ran = program.ran("included-body", "c++23", &[]);
    ran.publishes(3);
    let listed = ran.summary.get("template_lookups").unwrap();
    let [row] = rows(listed, "declared_only") else { panic!("{listed:?}") };
    assert!(get_str(row, "file").unwrap().ends_with("/own.h"), "{row:?}");
    assert_eq!(get_u64(row, "line"), Some(0));
    let line = ran.stdout.lines().find(|l| l.contains("no longer finds")).unwrap();
    assert!(line.contains("/own.h: template <class> int legacy::put("), "{line}");
}
