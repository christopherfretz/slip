//! The WP-268 fix round 4 neighbour hunt. Each attribute family is crossed
//! with its spellings, entities, positions and targets. A shape's key is
//! `family-spelling-entity-position-target`, and
//! `docs/requests/evidence/wp268-fr4-neighbours.tsv` records the Clang 19.1.7
//! result for every key and Slip's verdict at its Kiln pin.
//! The pins below are the shapes Clang rejects, or compiles to different
//! symbols, while Slip verifies at the pin.

use super::{Out, groups, str_at, wp261_run, wp268_not_parsed};
use slip_model::json::Value;

#[path = "wp285_shapes.rs"]
mod wp285;

/// One generated shape, parsed from its key.
struct Shape<'k> {
    key: &'k str,
    family: &'k str,
    spelling: &'k str,
    entity: &'k str,
    position: &'k str,
    target: &'k str,
}

impl<'k> Shape<'k> {
    fn parse(key: &'k str) -> Shape<'k> {
        let parts: Vec<&str> = key.split('-').collect();
        let [family, spelling, entity, position, target] = parts[..] else {
            panic!("bad shape key {key}");
        };
        Shape { key, family, spelling, entity, position, target }
    }

    fn attribute(&self) -> &'static str {
        match self.family {
            "unav" => "availability(android, unavailable)",
            "sfut" => "availability(android, strict, introduced=31)",
            "fut" => "availability(android, introduced=31)",
            "obs" => "availability(android, introduced=21, obsoleted=29)",
            "bare" => "availability",
            "err" => "error(\"boom\")",
            "warn" => "warning(\"boom\")",
            "reinit" => "reinitializes",
            "tacq" => "try_acquire_capability(true)",
            "tacqs" => "try_acquire_shared_capability(true)",
            "ptt" => "pointer_with_type_tag(mpi,1,2)",
            "att" => "argument_with_type_tag(mpi,1,2)",
            other => panic!("bad family {other}"),
        }
    }

    fn triple(&self) -> &'static str {
        match self.target {
            "xa" => "x86_64-linux-android30",
            "aa" => "aarch64-linux-android30",
            "xl" => "x86_64-unknown-linux-gnu",
            "al" => "aarch64-unknown-linux-gnu",
            other => panic!("bad target {other}"),
        }
    }

    fn subject_rule(&self) -> &'static str {
        if let Some(rule) = wp285::pragma_rule(self.spelling) {
            return rule;
        }
        match self.entity {
            "fn" | "ctmem" | "ctsm" | "fntmpl" | "fnspec" | "mstatic" | "mconst" | "mplain"
            | "param" | "memctl" => "function",
            "var" => "variable(is_global)",
            "rec" | "ctspec" | "union" => "record",
            "enr" => "enum_constant",
            "enum" => "enum",
            "ns" => "namespace",
            other => panic!("bad entity {other}"),
        }
    }

    /// The written attribute, or `None` for the pragma spelling.
    fn written(&self) -> Option<String> {
        let a = self.attribute();
        match self.spelling {
            "gnu" => Some(format!("__attribute__(({a}))")),
            "cxxgnu" => Some(format!("[[gnu::{a}]]")),
            "cxxclang" => Some(format!("[[clang::{a}]]")),
            "obj" => Some("ATTR".to_owned()),
            "call" => Some(format!("ATTR({a})")),
            "pragma" | "pmacro" => None,
            s if wp285::pragma_rule(s).is_some() => None,
            other => panic!("bad spelling {other}"),
        }
    }

    /// The image in namespace `ns`, with the attribute when `attributed`.
    fn source(&self, ns: &str, attributed: bool) -> String {
        let body = self.body(ns, attributed);
        match (attributed, self.spelling) {
            (true, "obj") => format!("#define ATTR __attribute__(({}))\n{body}", self.attribute()),
            (true, "call") => format!("#define ATTR(...) __attribute__((__VA_ARGS__))\n{body}"),
            _ => body,
        }
    }

    fn body(&self, ns: &str, attributed: bool) -> String {
        let plain = |body: &str| format!("namespace {ns} {{ {body} }}\n");
        let block = |body: &str, with: &dyn Fn(&str) -> String| match (attributed, self.written()) {
            (false, _) => plain(body),
            (true, Some(w)) => with(&w),
            (true, None) => {
                let pragma = format!(
                    "clang attribute push(__attribute__(({})), apply_to = {})",
                    self.attribute(),
                    self.subject_rule(),
                );
                if wp285::is_pragma_macro(self.spelling) {
                    format!(
                        "#define PUSH _Pragma({pragma:?})\n#define POP _Pragma(\"clang attribute pop\")\nPUSH\n{}POP\n",
                        plain(body)
                    )
                } else {
                    format!("#pragma {pragma}\n{}#pragma clang attribute pop\n", plain(body))
                }
            }
        };
        let pos = self.position;
        if let Some(kind) = self.entity.strip_prefix("mfp") {
            return Self::member_pointer(kind, ns, attributed.then(|| self.written()).flatten());
        }
        if let Some(body) = wp285::extra_body(self, ns, &plain, &block) {
            return body;
        }
        match self.entity {
            "fn" => {
                let used = format!("int u() {{ return {ns}::a(); }}\n");
                let decl = block("int a();", &|w| plain(&format!("{w} int a();")));
                match pos {
                    "first" => decl + &used,
                    "redb" => plain("int a();") + &decl + &used,
                    "reda" => plain("int a();") + &used + &decl,
                    _ => {
                        block("int a() { return 1; }", &|w| {
                            plain(&format!("{w} int a() {{ return 1; }}"))
                        }) + &used
                    }
                }
            }
            "var" => {
                let used = format!("int u() {{ return {ns}::v; }}\n");
                let decl = block("extern int v;", &|w| plain(&format!("{w} extern int v;")));
                match pos {
                    "first" => decl + &used,
                    "redb" => plain("extern int v;") + &decl + &used,
                    "reda" => plain("extern int v;") + &used + &decl,
                    _ => block("int v = 1;", &|w| plain(&format!("{w} int v = 1;"))) + &used,
                }
            }
            "rec" => {
                let used = format!("int u() {{ {ns}::S s{{1}}; return s.x; }}\n");
                let fwd = block("struct S;", &|w| plain(&format!("struct {w} S;")));
                let full = block("struct S { int x; };", &|w| {
                    plain(&format!("struct {w} S {{ int x; }};"))
                });
                match pos {
                    "first" => fwd + &plain("struct S { int x; };") + &used,
                    "redb" => plain("struct S;") + &full + &used,
                    "reda" => plain("struct S { int x; };") + &used + &fwd,
                    _ => full + &used,
                }
            }
            "enr" => {
                block("enum E { e };", &|w| plain(&format!("enum E {{ e {w} }};")))
                    + &format!("int u() {{ return {ns}::e; }}\n")
            }
            _ => {
                let used = format!("int u() {{ return {ns}::a(); }}\n");
                let opening = |body: &str| {
                    block(body, &|w| {
                        if w.starts_with("[[") {
                            format!("namespace {w} {ns} {{ {body} }}\n")
                        } else {
                            format!("namespace {ns} {w} {{ {body} }}\n")
                        }
                    })
                };
                match pos {
                    "first" => opening("int a();") + &used,
                    "redb" => plain("int a();") + &opening("int b();") + &used,
                    _ => plain("int a();") + &used + &opening("int b();"),
                }
            }
        }
    }

    /// A pointer to member function in position `kind`, with the written
    /// attribute `w` in front of its declaration.
    fn member_pointer(kind: &str, ns: &str, w: Option<String>) -> String {
        let w = w.map(|w| format!("{w} ")).unwrap_or_default();
        let m = "int (S::*p)(void*, int)";
        let (body, used) = match kind {
            "var" => (format!("{w}{m};"), format!("{ns}::p != nullptr")),
            "sm" => (
                format!("struct T {{ {w}static {m}; }}; int (S::*T::p)(void*, int) = nullptr;"),
                format!("{ns}::T::p != nullptr"),
            ),
            "field" => {
                (format!("struct T {{ {w}{m}; }};"), format!("{ns}::T{{nullptr}}.p != nullptr"))
            }
            "param" => {
                (format!("int f({w}{m}) {{ return p != nullptr; }}"), format!("{ns}::f(nullptr)"))
            }
            "td" => {
                (format!("{w}typedef int (S::*P)(void*, int);"), format!("{ns}::P{{}} != nullptr"))
            }
            "alias" => {
                (format!("using P {w}= int (S::*)(void*, int);"), format!("{ns}::P{{}} != nullptr"))
            }
            "local" => (
                format!("int f() {{ {w}{m} = nullptr; return p != nullptr; }}"),
                format!("{ns}::f()"),
            ),
            other => panic!("bad member pointer position {other}"),
        };
        format!("struct S;\nnamespace {ns} {{ {body} }}\nint u() {{ return {used}; }}\n")
    }

    fn verify(&self) -> (Out, Value) {
        let pre = self.source("legacy", false);
        let post = self.source("acme", true);
        wp261_run(
            &format!("wp268-fr4-{}", self.key),
            &[("m.cpp", &pre, &post)],
            &[("m.cpp", &format!("--target={}", self.triple()))],
            "relocate legacy => :: acme",
            None,
        )
    }

    /// The name Clang gives the attributed entity.
    fn subject_name(&self) -> &'static str {
        match self.entity {
            "fn" => "a",
            "var" => "v",
            "rec" => "S",
            "enr" => "e",
            _ => "acme",
        }
    }
}

/// The keys of `families x spellings x entity-positions x targets`.
fn cross(families: &[&str], spellings: &[&str], places: &[&str], targets: &[&str]) -> Vec<String> {
    let mut keys = Vec::new();
    for f in families {
        for s in spellings {
            for p in places {
                for t in targets {
                    keys.push(format!("{f}-{s}-{p}-{t}"));
                }
            }
        }
    }
    keys
}

/// Runs `check` on every key on a few threads and reports every failure.
fn run_all(keys: &[String], check: &(dyn Fn(&Shape<'_>) -> Result<(), String> + Sync)) {
    let failures = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(key) = keys.get(i) else { break };
                    let shape = Shape::parse(key);
                    if let Err(e) = check(&shape) {
                        failures.lock().unwrap().push(format!("{key}: {e}"));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} of {} shapes:\n{}",
        failures.len(),
        keys.len(),
        failures.join("\n")
    );
}

fn diagnosed(keys: &[String], diagnostic: &(dyn Fn(&Shape<'_>) -> String + Sync)) {
    run_all(keys, &|shape| {
        let (out, report) = shape.verify();
        wp268_not_parsed(&out, &report, &diagnostic(shape))
    });
}

fn changed(keys: &[String]) {
    run_all(keys, &|shape| {
        let (out, report) = shape.verify();
        let unit = match shape.entity {
            "fn" => "legacy::a()",
            _ => "legacy::v",
        };
        let got = groups(&report);
        if out.code() == Some(1)
            && str_at(&report, "verdict") == "not_verified"
            && got == [("changed".to_owned(), unit.to_owned())]
        {
            Ok(())
        } else {
            Err(format!("expected changed {unit}, got {got:?}, {out:?}"))
        }
    });
}

const ANDROID: &[&str] = &["xa", "aa"];
const TARGETS: &[&str] = &["xa", "aa", "xl", "al"];

/// Where an Android availability attribute is diagnosed at the use: every
/// place but a redeclaration after it.
const BEFORE_USE: &[&str] = &[
    "fn-first",
    "fn-redb",
    "fn-def",
    "var-first",
    "var-redb",
    "var-def",
    "rec-first",
    "rec-redb",
    "rec-def",
    "enr-def",
    "ns-first",
    "ns-redb",
];
const NOT_A_FUNCTION: &[&str] = &[
    "var-first",
    "var-redb",
    "var-reda",
    "var-def",
    "rec-first",
    "rec-redb",
    "rec-reda",
    "rec-def",
    "enr-def",
    "ns-first",
    "ns-redb",
    "ns-reda",
];
const EVERYWHERE: &[&str] = &[
    "fn-first",
    "fn-redb",
    "fn-reda",
    "fn-def",
    "var-first",
    "var-redb",
    "var-reda",
    "var-def",
    "rec-first",
    "rec-redb",
    "rec-reda",
    "rec-def",
    "enr-def",
    "ns-first",
    "ns-redb",
    "ns-reda",
];
const MEMBER_POINTERS: &[&str] = &[
    "mfpvar-def",
    "mfpsm-def",
    "mfpfield-def",
    "mfpparam-def",
    "mfptd-def",
    "mfpalias-def",
    "mfplocal-def",
];

/// The attribute as Kiln names it at `-fclang-compat=22`: scoped when
/// written in C++11 syntax.
fn shown(shape: &Shape<'_>, name: &str) -> String {
    match shape.spelling {
        "cxxgnu" => format!("gnu::{name}"),
        "cxxclang" => format!("clang::{name}"),
        _ => name.to_owned(),
    }
}

/// The evidence column a pinned diagnostic must equal.
#[derive(Clone, Copy)]
enum Column {
    /// Kiln main's text at its default `-fclang-compat=22`.
    Kiln,
    /// Kiln main's text at `-fclang-compat=19`.
    Kiln19,
    /// Clang 19's text, which names the attribute unscoped (Kiln main still
    /// accepts these shapes).
    Clang,
}

/// What Slip must report for every key of a pin once its owner lands.
#[derive(Clone, Copy)]
enum Expect {
    /// `not_parsed`, with this diagnostic, which the evidence records in `Column`.
    Diagnosed(fn(&Shape<'_>) -> String, Column),
    /// `not_verified`, with the used entity changed: Clang rejects the post
    /// image only in code generation, or compiles it to other symbols.
    Changed,
}

/// One ignored neighbour test: its name, its keys and its expectation.
struct Pin {
    test: &'static str,
    keys: fn() -> Vec<String>,
    expect: Expect,
}

impl Pin {
    fn run(&self) {
        let keys = (self.keys)();
        match self.expect {
            Expect::Diagnosed(diagnostic, _) => diagnosed(&keys, &diagnostic),
            Expect::Changed => changed(&keys),
        }
    }
}

fn error_name(shape: &Shape<'_>) -> &'static str {
    if shape.family == "err" { "error" } else { "warning" }
}

const PINS: &[Pin] = &[
    // Kiln main `889e6a2a0` gives exactly these diagnostics for all 144 shapes.
    Pin {
        test: "android_availability_neighbours",
        keys: || cross(&["unav", "sfut"], &["gnu", "cxxclang", "pragma"], BEFORE_USE, ANDROID),
        expect: Expect::Diagnosed(
            |shape| {
                let why = match shape.family {
                    "unav" => "not available on Android",
                    _ => "introduced in Android 31 android",
                };
                format!("'{}' is unavailable: {why}", shape.subject_name())
            },
            Column::Kiln,
        ),
    },
    // Clang turns the undefined reference WEAK. So does Kiln main `889e6a2a0`
    // for all 24 shapes (kiln-helper confirmed WP-4306 covers the pragma and
    // redeclared forms).
    Pin {
        test: "android_future_weak_import_neighbours",
        keys: || {
            cross(
                &["fut"],
                &["gnu", "cxxclang", "pragma"],
                &["fn-first", "fn-redb", "var-first", "var-redb"],
                ANDROID,
            )
        },
        expect: Expect::Changed,
    },
    // Kiln main `889e6a2a0` gives exactly these diagnostics for all 48 shapes.
    Pin {
        test: "error_attribute_on_a_redeclaration",
        keys: || {
            cross(&["err", "warn"], &["gnu", "cxxgnu", "pragma"], &["fn-redb", "fn-reda"], TARGETS)
        },
        expect: Expect::Diagnosed(
            |shape| {
                format!(
                    "'{}' attribute does not appear on the first declaration",
                    shown(shape, error_name(shape))
                )
            },
            Column::Kiln,
        ),
    },
    // Kiln main `889e6a2a0` gives exactly these diagnostics for all 192 shapes.
    Pin {
        test: "error_attribute_on_a_non_function",
        keys: || cross(&["err", "warn"], &["gnu", "cxxgnu"], NOT_A_FUNCTION, TARGETS),
        expect: Expect::Diagnosed(
            |shape| {
                format!("'{}' attribute only applies to functions", shown(shape, error_name(shape)))
            },
            Column::Kiln,
        ),
    },
    // Clang rejects the call in code generation; so does Kiln main
    // `889e6a2a0` (`"dontcall-error": boom`) for all 24 shapes.
    Pin {
        test: "error_attribute_on_a_called_function",
        keys: || cross(&["err"], &["gnu", "cxxgnu", "pragma"], &["fn-first", "fn-def"], TARGETS),
        expect: Expect::Changed,
    },
    // Kiln main `889e6a2a0` still accepts all 192 shapes.
    Pin {
        test: "bare_availability_neighbours",
        keys: || cross(&["bare"], &["gnu", "cxxclang", "pragma"], EVERYWHERE, TARGETS),
        expect: Expect::Diagnosed(
            |shape| format!("'{}' attribute takes one argument", shown(shape, "availability")),
            Column::Clang,
        ),
    },
    // Kiln main `889e6a2a0` still accepts all 128 shapes: the subject cells of
    // `reinitializes` are unmodelled (`??`) in its subject table.
    Pin {
        test: "reinitializes_neighbours",
        keys: || cross(&["reinit"], &["gnu", "cxxclang"], EVERYWHERE, TARGETS),
        expect: Expect::Diagnosed(
            |shape| {
                format!(
                    "'{}' attribute only applies to non-static non-const member functions",
                    shown(shape, "reinitializes")
                )
            },
            Column::Clang,
        ),
    },
    // Clang 19 rejects these subjects and clang 22 accepts them with a warning.
    // Kiln main `889e6a2a0` accepts all 304 shapes at its default
    // `-fclang-compat=22` and gives exactly these clang 19 diagnostics at
    // `-fclang-compat=19`, which names the attribute unscoped.
    Pin {
        test: "compat_level_subject_neighbours",
        keys: || {
            let capability =
                cross(&["tacq", "tacqs"], &["gnu", "cxxclang"], NOT_A_FUNCTION, TARGETS);
            let type_tag = cross(&["ptt", "att"], &["gnu", "cxxclang"], MEMBER_POINTERS, TARGETS);
            [capability, type_tag].concat()
        },
        expect: Expect::Diagnosed(
            |shape| {
                let (name, subject) = match shape.family {
                    "tacq" => ("try_acquire_capability", "functions"),
                    "tacqs" => ("try_acquire_shared_capability", "functions"),
                    "ptt" => ("pointer_with_type_tag", "non-K&R-style functions"),
                    _ => ("argument_with_type_tag", "non-K&R-style functions"),
                };
                format!("'{name}' attribute only applies to {subject}")
            },
            Column::Kiln19,
        ),
    },
];

fn pin(test: &str) -> &'static Pin {
    PINS.iter().find(|p| p.test == test).unwrap_or_else(|| panic!("no pin {test}"))
}

#[test]
#[ignore = "Kiln WP-4306"]
fn android_availability_neighbours() {
    pin("android_availability_neighbours").run();
}

#[test]
#[ignore = "Kiln WP-4306, requires Slip classification of AVAILABILITY"]
fn android_future_weak_import_neighbours() {
    pin("android_future_weak_import_neighbours").run();
}

#[test]
#[ignore = "Kiln WP-4308"]
fn error_attribute_on_a_redeclaration() {
    pin("error_attribute_on_a_redeclaration").run();
}

#[test]
#[ignore = "Kiln WP-4308"]
fn error_attribute_on_a_non_function() {
    pin("error_attribute_on_a_non_function").run();
}

#[test]
#[ignore = "Kiln WP-4308, requires Slip classification of ERROR"]
fn error_attribute_on_a_called_function() {
    pin("error_attribute_on_a_called_function").run();
}

#[test]
#[ignore = "Kiln WP-4415"]
fn bare_availability_neighbours() {
    pin("bare_availability_neighbours").run();
}

#[test]
#[ignore = "Kiln WP-4370"]
fn reinitializes_neighbours() {
    pin("reinitializes_neighbours").run();
}

#[test]
#[ignore = "design 257r limit 5 / WP-284 (compat level; Slip will run Kiln at the compile command compiler's level)"]
fn compat_level_subject_neighbours() {
    pin("compat_level_subject_neighbours").run();
}

/// The hunt's evidence: Clang 19.1.7, Kiln main and Slip's verdict per shape.
const EVIDENCE: &str = include_str!("../../../../docs/requests/evidence/wp268-fr4-neighbours.tsv");

/// The evidence still describes these generated sources, and the pins above
/// hold exactly the shapes it records as wrong answers (Clang rejects the
/// post-image, or compiles it to other symbols, while Slip verifies), each
/// with the diagnostic the evidence records. Runs no compiler and no Slip.
#[test]
fn wp268_fr4_pins_match_the_evidence() {
    let mut fnv: u64 = 0xcbf2_9ce4_8422_2325;
    let mut hash = |bytes: &[u8]| {
        for b in bytes {
            fnv ^= u64::from(*b);
            fnv = fnv.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let mut recorded = None;
    // Each wrong answer: its key, the row's pin column, Clang's and Kiln's
    // letters and the row's resolved diagnostics.
    let mut wrong = std::collections::BTreeMap::new();
    let mut problems = Vec::new();
    for line in EVIDENCE.lines() {
        if let Some(h) = line.strip_prefix("# sources-fnv1a64 ") {
            recorded = h.split(' ').next().map(str::to_owned);
        }
        if line.starts_with('#') || line.starts_with("shape\t") {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let [row, clang, slip, kiln, kiln19, clang_error, kiln_error, kiln19_error, pinned] =
            cols[..]
        else {
            panic!("bad evidence row {line:?}");
        };
        let same = |e: &'static str| if e == "=" { clang_error } else { e };
        let mut has_wrong = false;
        for (i, t) in TARGETS.iter().enumerate() {
            let key = format!("{row}-{t}");
            let shape = Shape::parse(&key);
            hash(key.as_bytes());
            hash(b"\0");
            hash(shape.source("legacy", false).as_bytes());
            hash(b"\0");
            hash(shape.source("acme", true).as_bytes());
            hash(b"\0");
            let letter = |s: &str| s.as_bytes()[i] as char;
            if "RCD".contains(letter(clang)) && letter(slip) == 'V' {
                has_wrong = true;
                let errors = [clang_error, same(kiln_error), same(kiln19_error)];
                wrong.insert(key, (pinned, letter(clang), letter(kiln), letter(kiln19), errors));
            }
        }
        if !has_wrong && pinned != "-" {
            problems.push(format!("{row}: no wrong answer but pinned to {pinned}"));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for p in PINS {
        for key in (p.keys)() {
            let Some((pinned, clang, kiln, kiln19, [clang_error, kiln_error, kiln19_error])) =
                wrong.get(&key)
            else {
                problems.push(format!("{key}: pinned by {} but not a wrong answer", p.test));
                continue;
            };
            if !seen.insert(key.clone()) {
                problems.push(format!("{key}: pinned twice"));
            }
            if *pinned != p.test {
                problems.push(format!("{key}: pinned by {}, evidence says {pinned}", p.test));
            }
            let shape = Shape::parse(&key);
            match p.expect {
                Expect::Changed => {
                    if !"CD".contains(*clang) || kiln != clang {
                        problems.push(format!("{key}: clang {clang}, kiln {kiln} for a change"));
                    }
                }
                Expect::Diagnosed(diagnostic, column) => {
                    let expected = diagnostic(&shape);
                    let (ok, recorded) = match column {
                        Column::Kiln => (*kiln == 'R', *kiln_error),
                        Column::Kiln19 => (*kiln19 == 'R', *kiln19_error),
                        Column::Clang => (*clang == 'R', *clang_error),
                    };
                    let expected = match column {
                        Column::Clang => {
                            expected.replacen("'gnu::", "'", 1).replacen("'clang::", "'", 1)
                        }
                        _ => expected,
                    };
                    if !ok || recorded != expected {
                        problems.push(format!(
                            "{key}: expects {expected:?}, evidence records {recorded:?}"
                        ));
                    }
                }
            }
        }
    }
    for key in wrong.keys().filter(|k| !seen.contains(*k)) {
        problems.push(format!("{key}: wrong answer with no pin"));
    }
    let computed = format!("{fnv:016x}");
    if recorded.as_deref() != Some(computed.as_str()) {
        problems.push(format!("sources hash {computed}, evidence records {recorded:?}"));
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
    assert_eq!(wrong.len(), 1056);
}
