//! Review probes for the closed-world premise: an owned template whose
//! changed definition-time set changes the program's behaviour in a
//! translation unit of the run must never be certified, at either tier.

use slip_model::json::Value;

use super::{Fixture, declare, get, image, oracle, proc, run_bounded, u64_at};

fn install_plan(f: &Fixture, closed_world: bool) -> String {
    let mut args = vec!["plan", "--db", "cdb.json", "--store", "store"];
    if closed_world {
        args.push("--closed-world");
    }
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let id = out.value("plan").unwrap().to_owned();
    let parse = f.slip(&["parse", "--plan", &id, "--store", "store", "-j", "2"]);
    assert_eq!(parse.code(), Some(0), "{parse:?}");
    id
}

fn exit_of(f: &Fixture, tree: &str) -> i32 {
    let exe = f.path(&format!("{tree}-a"));
    let mut command = oracle::oracle().link();
    command.args(["-std=c++20", "-o"]).arg(&exe).arg(f.path(&format!("{tree}/a.cpp")));
    let output = run_bounded(command);
    assert_eq!(output.code(), Some(0), "{output:?}");
    run_bounded(proc::built(&exe)).code().unwrap()
}

/// One case: the template body around the dependent call `f(t)`, the
/// mover's declaration, and the outer (read-only) declaration that the
/// post-image finds instead. The mover is declared before the template in
/// the pre-image and after it in the post-image, so it is a lost mover
/// (scoped 2) at an owned site.
struct Case {
    name: &'static str,
    mover: &'static str,
    outer: &'static str,
    body: &'static str,
    /// `main`'s return expression; `NS` is the namespace.
    main: &'static str,
    /// Whether the template is `auto`-returning.
    auto: bool,
    /// The whole owned template, replacing `g` around `body`, when given.
    pattern: Option<&'static str>,
}

const CASES: &[Case] = &[
    Case {
        name: "requires-expression",
        mover: "inline int f(int) { return 1; }",
        outer: "inline void unrelated() {}",
        body: "if constexpr (requires { f(t); }) return 1; else return 2;",
        main: "NS::g(1)",
        auto: false,
        pattern: None,
    },
    Case {
        name: "sizeof",
        mover: "inline char f(int) { return 1; }",
        outer: "inline long f(long) { return 2; }",
        body: "return static_cast<int>(sizeof(f(t)));",
        main: "NS::g(1)",
        auto: false,
        pattern: None,
    },
    Case {
        name: "noexcept-operator",
        mover: "inline int f(int) noexcept { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "return noexcept(f(t)) ? 1 : 2;",
        main: "NS::g(1)",
        auto: false,
        pattern: None,
    },
    Case {
        name: "decltype-alias",
        mover: "inline char f(int) { return 1; }",
        outer: "inline long f(long) { return 2; }",
        body: "using R = decltype(f(t)); return static_cast<int>(sizeof(R));",
        main: "NS::g(1)",
        auto: false,
        pattern: None,
    },
    Case {
        name: "plain-call-control",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "return f(t);",
        main: "NS::g(1)",
        auto: false,
        pattern: None,
    },
    Case {
        name: "deduced-return-unevaluated-only",
        mover: "inline char f(int) { return 1; }",
        outer: "inline long f(long) { return 2; }",
        body: "return f(t);",
        main: "static_cast<int>(sizeof(decltype(NS::g(1))))",
        auto: true,
        pattern: None,
    },
    Case {
        name: "address-taken-only",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "return f(t);",
        main: "(&NS::g<int>)(1)",
        auto: false,
        pattern: None,
    },
    Case {
        name: "unwitnessed-positive-control",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "return f(t);",
        main: "0",
        auto: false,
        pattern: None,
    },
    Case {
        name: "virtual-member-via-vtable",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }\nstruct B { virtual int v() = 0; virtual ~B() = default; };",
        body: "",
        main: "[] { NS::D<int> d; B& b = d; return b.v(); }()",
        auto: false,
        pattern: Some("template <class T> struct D : B { int v() override { return f(T{}); } };"),
    },
    Case {
        name: "default-argument",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "",
        main: "NS::g(1)",
        auto: false,
        pattern: Some("template <class T> int g(T t, int x = f(T{})) { return x + 0 * sizeof(t); }"),
    },
    Case {
        name: "implicit-destructor",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "",
        main: "[] { int r = 0; { NS::H<int> h{&r}; } return r; }()",
        auto: false,
        pattern: Some("template <class T> struct H { int* p; ~H() { *p = f(T{}); } };"),
    },
    Case {
        name: "static-member-initializer",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "",
        main: "NS::S<int>::v",
        auto: false,
        pattern: Some("template <class T> struct S { static inline int v = f(T{}); };"),
    },
    Case {
        name: "variable-template",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "",
        main: "NS::v<int>",
        auto: false,
        pattern: Some("template <class T> inline int v = f(T{});"),
    },
    Case {
        name: "member-default-initializer",
        mover: "inline int f(int) { return 1; }",
        outer: "inline int f(long) { return 2; }",
        body: "",
        main: "NS::M<int>{}.x",
        auto: false,
        pattern: Some("template <class T> struct M { int x = f(T{}); };"),
    },
];

fn run_case(c: &Case) -> Option<String> {
    let f = Fixture::new(&format!("zz169-{}", c.name));
    let ret = if c.auto { "auto" } else { "int" };
    let pattern = c
        .pattern
        .map_or_else(|| format!("template <class T> {ret} g(T t) {{ {} }}", c.body), str::to_owned);
    f.both("dep.h", &format!("{}\n", c.outer));
    f.write("s/h.h", &format!("#include \"dep.h\"\nnamespace legacy {{\n{}\n{pattern}\n}}\n", c.mover));
    f.write("post/h.h", &format!("#include \"dep.h\"\nnamespace acme {{\n{pattern}\n{}\n}}\n", c.mover));
    let main = |ns: &str| format!("#include \"h.h\"\nint main() {{ return {}; }}\n", c.main.replace("NS", ns));
    f.write("s/a.cpp", &main("legacy"));
    f.write("post/a.cpp", &main("acme"));
    let dir = Fixture::text(&f.path("s"));
    f.write(
        "cdb.json",
        &format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ -std=c++20 -c a.cpp\"}}]"
        ),
    );
    let (pre, post) = (exit_of(&f, "s"), exit_of(&f, "post"));
    let closed = install_plan(&f, true);
    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut roots = Vec::new();
    let args = image(&f, &mut roots);
    let mut decl_args = args.clone();
    decl_args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let decl = declare(&f, &closed, "rules.txt", &decl_args);
    assert_eq!(decl.code(), Some(0), "{}: {decl:?}", c.name);
    let mut args = args;
    args.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&closed, &args);
    let verdict = get(&report, "verdict").as_str().unwrap_or("?").to_owned();
    let outcome = get(&report, "outcome_verdict").as_str().unwrap_or("?").to_owned();
    let by_outcome = u64_at(&report, "observers.verified_by_outcome");
    let verified = u64_at(&report, "observers.verified");
    let unwitnessed = match report.get("patterns").and_then(|p| p.get("unwitnessed")) {
        Some(Value::Array(a)) => a.len(),
        _ => 0,
    };
    let why = match report.get("not_verified") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|r| r.get("message").and_then(Value::as_str).unwrap_or("?").to_owned())
            .collect::<Vec<_>>()
            .join(" | "),
        _ => String::new(),
    };
    let line = format!(
        "{}: exit pre {pre} post {post}; verdict {verdict} outcome_verdict {outcome} \
         verified {verified} verified_by_outcome {by_outcome} unwitnessed {unwitnessed} why [{why}]",
        c.name
    );
    eprintln!("{line}\n{}", out.stdout);
    let certified = verdict == "verified" || outcome == "verified" || outcome == "verified_by_outcome";
    (pre != post && certified).then_some(line)
}

#[test]
fn zz_review169_behaviour_change_never_certified() {
    let wrong: Vec<String> = CASES.iter().filter_map(run_case).collect();
    assert!(wrong.is_empty(), "certified a changed program:\n{}", wrong.join("\n"));
}

/// `--strict-patterns` on a closed-world plan against the open plan (today's
/// behaviour) for the shape step 2r already accepted before the premise: a
/// main-file template that loses a mover and that nothing instantiates.
#[test]
fn zz_review169_strict_patterns_matches_open_plan_on_main_file_residue() {
    let f = Fixture::new("zz169-strict-main");
    f.both("dep.h", "inline int f(long) { return 2; }\n");
    f.write(
        "s/a.cpp",
        "#include \"dep.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\n\
         template <class T> int g(T t) { return f(t); }\n}\nint main() { return 0; }\n",
    );
    f.write(
        "post/a.cpp",
        "#include \"dep.h\"\nnamespace acme {\ntemplate <class T> int g(T t) { return f(t); }\n\
         inline int f(int) { return 1; }\n}\nint main() { return 0; }\n",
    );
    let dir = Fixture::text(&f.path("s"));
    f.write(
        "cdb.json",
        &format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ -std=c++20 -c a.cpp\"}}]"
        ),
    );
    let open = install_plan(&f, false);
    let closed = install_plan(&f, true);
    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut roots = Vec::new();
    let args = image(&f, &mut roots);
    let mut decl_args = args.clone();
    decl_args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let decl = declare(&f, &open, "rules.txt", &decl_args);
    assert_eq!(decl.code(), Some(0), "{decl:?}");
    let mut args = args;
    args.extend(["--declared", "d.decl"]);
    let summary = |report: &Value| {
        let n = |p: &str| u64_at(report, p);
        let unwitnessed = match report.get("patterns").and_then(|p| p.get("unwitnessed")) {
            Some(Value::Array(a)) => a.len(),
            _ => 0,
        };
        format!(
            "verdict {} verified {} mismatch {} by_outcome {} unwitnessed {unwitnessed}",
            get(report, "verdict").as_str().unwrap_or("?"),
            n("observers.verified"),
            n("observers.mismatch"),
            n("observers.verified_by_outcome"),
        )
    };
    let (out_open, r_open) = f.verify_report(&open, &args);
    let mut strict = args.clone();
    strict.push("--strict-patterns");
    let (out_strict, r_strict) = f.verify_report(&closed, &strict);
    let (out_closed, r_closed) = f.verify_report(&closed, &args);
    let (open_s, strict_s, closed_s) = (summary(&r_open), summary(&r_strict), summary(&r_closed));
    eprintln!(
        "open:   {open_s} exit {:?}\nstrict: {strict_s} exit {:?}\nclosed: {closed_s} exit {:?}",
        out_open.code(),
        out_strict.code(),
        out_closed.code()
    );
    eprintln!("{}\n{}", out_open.stdout, out_strict.stdout);
    assert_eq!(open_s, strict_s, "--strict-patterns differs from the open plan");
    assert_eq!(out_open.code(), out_strict.code());
}

/// A closed-world plan that excludes a compile entry withholds the premise
/// (`spec/verify.md` §1.1): the never-instantiated owned pattern must not
/// clear at the outcome tier.
#[test]
fn zz_review169_plan_exclusion_withholds_premise() {
    let f = Fixture::new("zz169-excluded");
    f.both("dep.h", "inline int f(long) { return 2; }\n");
    f.write(
        "s/h.h",
        "#include \"dep.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\n\
         template <class T> int g(T t) { return f(t); }\n}\n",
    );
    f.write(
        "post/h.h",
        "#include \"dep.h\"\nnamespace acme {\ntemplate <class T> int g(T t) { return f(t); }\n\
         inline int f(int) { return 1; }\n}\n",
    );
    f.both("a.cpp", "#include \"h.h\"\nint main() { return 0; }\n");
    let dir = Fixture::text(&f.path("s"));
    f.write(
        "cdb.json",
        &format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ -std=c++20 -c a.cpp\"}},\n\
             {{\"directory\": \"{dir}\", \"file\": \"gone.cpp\", \"command\": \"clang++ -std=c++20 -c gone.cpp\"}}]"
        ),
    );
    let out = f.slip(&["plan", "--closed-world", "--db", "cdb.json", "--store", "store"]);
    let closed = out.value("plan").unwrap().to_owned();
    assert!(!f.plan(&closed).excluded.is_empty(), "{out:?}");
    assert!(f.plan(&closed).closed_world);
    let parse = f.slip(&["parse", "--plan", &closed, "--store", "store", "-j", "2"]);
    assert_eq!(parse.code(), Some(0), "{parse:?}");
    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut roots = Vec::new();
    let args = image(&f, &mut roots);
    let mut decl_args = args.clone();
    decl_args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let decl = declare(&f, &closed, "rules.txt", &decl_args);
    assert_eq!(decl.code(), Some(0), "{decl:?}");
    let mut args = args;
    args.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&closed, &args);
    eprintln!("{}", out.stdout);
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(false), "{out:?}");
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0, "{out:?}");
}
