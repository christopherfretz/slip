//! A script transform through the pipeline (`docs/wp/WP-092.md`): `slip
//! map --transform` runs a constexpr C++ transform of
//! `resource/examples/` once per observer, and its claims go through the
//! reduce, check and apply of the native rename (`spec/edits.md` §10.1).
//!
//! Every subject has two translation units and a header both include, so
//! that each claim in the header is made by two observers: where they
//! agree the edit is shared; where they disagree the site is refused
//! (§5.3, §5.5).

#![cfg(target_os = "linux")]
#![allow(dead_code, unused_imports)]
//! Reviewer probes for WP-291 (Rule S). Helpers copied from transform_map.rs.

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_model::editset::{Cause, EditSet, SetState};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const BOUND: Duration = Duration::from_mins(3);

/// `resource/examples/<file>` of the repository.
fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource/examples").join(file)
}

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, &format!("wp092-{name}")).unwrap();
        Tree { root: scratch.canonicalized().unwrap() }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path(rel)).unwrap()
    }

    /// `cdb.json` compiling each `(unit, extra arguments)` as C++17.
    fn db(&self, units: &[(&str, &str)]) {
        let dir = self.root.to_str().unwrap();
        let items: Vec<String> = units
            .iter()
            .map(|(u, extra)| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                     -std=c++17 {extra} -c {u}\"}}"
                )
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    }

    /// Every file under `src/`, by relative path.
    fn snapshot(&self) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        for e in std::fs::read_dir(self.path("src")).unwrap().flatten() {
            let rel = format!("src/{}", e.file_name().to_str().unwrap());
            m.insert(rel.clone(), self.read(&rel));
        }
        m
    }

    fn slip(&self, args: &[&str], env: &[(&str, &Path)]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&*self.root);
        for (k, v) in env {
            cmd.env(k, v);
        }
        run_bounded(cmd)
    }

    fn plan(&self) -> String {
        let out = self.slip(&["plan", "--db", "cdb.json", "--store", "store"], &[]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        out.value("plan").unwrap().to_owned()
    }

    fn edit_set(&self, id: &str) -> EditSet {
        let p = self.path("store").join("edits").join(format!("{id}.edts"));
        EditSet::from_bytes(&std::fs::read(p).unwrap()).unwrap()
    }

    /// The four stages of §10.1 for `transform` with `args`: `map`,
    /// `reduce`, `check` and, if the check verified, `apply --write`.
    fn run(&self, transform: &Path, args: &[&str], jobs: &str, times: &Path) -> Stages {
        let plan = self.plan();
        let mut map = vec![
            "map",
            "--plan",
            &plan,
            "--transform",
            transform.to_str().unwrap(),
            "--owned",
            "src",
            "--store",
            "store",
            "-j",
            "1",
            "--worker-jobs",
            jobs,
        ];
        for a in args {
            map.extend(["--transform-arg", a]);
        }
        let map = self.slip(&map, &[("SLIP_TRANSFORM_TIMES", times)]);
        let reduce =
            self.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"], &[]);
        let edits = reduce.id("edits");
        let check = self.slip(
            &["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"],
            &[],
        );
        let apply = check.has_line("state verified").then(|| {
            self.slip(
                &["apply", "--result", &check.id("result"), "--write", "--store", "store"],
                &[],
            )
        });
        Stages { map, reduce, check, apply, set: self.edit_set(&edits) }
    }
}

#[derive(Debug)]
struct Stages {
    map: Out,
    reduce: Out,
    check: Out,
    apply: Option<Out>,
    set: EditSet,
}

impl Stages {
    fn counter(&self, name: &str) -> u64 {
        self.set.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    }

    /// The most observers that made one accepted edit.
    fn most_observers(&self) -> u64 {
        self.set.edits.iter().map(|e| e.observers).max().unwrap_or(0)
    }
}

#[derive(Debug)]
struct Out {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Out {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    fn id(&self, key: &str) -> String {
        let v = self.value(key).unwrap_or_else(|| panic!("no `{key}` line: {self:?}"));
        v.split(':').next().unwrap().to_owned()
    }

    fn has_line(&self, prefix: &str) -> bool {
        self.stdout.lines().any(|l| l.starts_with(prefix))
    }
}

fn run_bounded(mut cmd: Command) -> Out {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start slip");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let status = wait_bounded(&mut child, BOUND);
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child, bound: Duration) -> ExitStatus {
    let deadline = Instant::now() + bound;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {bound:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The lines the workers wrote under `dir` (`SLIP_TRANSFORM_TIMES`), as
/// fields, one line per job.
fn times(dir: &Path) -> Vec<Vec<String>> {
    let mut lines = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        for line in std::fs::read_to_string(e.path()).unwrap().lines() {
            lines.push(line.split('\t').map(str::to_owned).collect());
        }
    }
    lines
}
/// The counter `name` of each verify shard of round 1 (one per observer).
fn verify_counters(t: &Tree, name: &str) -> Vec<u64> {
    let plans: Vec<_> =
        std::fs::read_dir(t.path("store/shards")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(plans.len(), 1, "{plans:?}");
    let mut values = Vec::new();
    for e in std::fs::read_dir(plans[0].join("verify.1")).unwrap().flatten() {
        let shard = slip_model::Shard::from_bytes(&std::fs::read(e.path()).unwrap()).unwrap();
        values.push(shard.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value));
    }
    values
}

/// `check` again over the round's edit set, with `extra` arguments.
fn check_again(t: &Tree, s: &Stages, extra: &[&str]) -> Out {
    let plan = t.plan();
    let edits = s.reduce.id("edits");
    let mut args =
        vec!["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"];
    args.extend(extra);
    t.slip(&args, &[])
}
// WP-291 (`spec/verify.md` §4.5, Rule S): a declared change is a site.

/// A tree whose `src/lib.h` declares `lib::foo` and `lib::bar` (two `int`
/// parameters, returning `int` unless `lib` declares them itself) and
/// then holds `lib`, all in namespace `lib`; `src/a.cpp` includes it and
/// holds `a`. One unit, compiled as `std` (`-std=c++17` or later).
fn site_tree(name: &str, std: &str, lib: &str, a: &str) -> Tree {
    let t = Tree::new(name);
    let decls = if lib.contains(" foo(int") {
        String::new()
    } else {
        "int foo(int a, int b);\nint bar(int a, int b);\n".to_owned()
    };
    t.write("src/lib.h", &format!("#pragma once\nnamespace lib {{\n{decls}{lib}}}\n"));
    t.write("src/a.cpp", &format!("#include \"lib.h\"\n{a}"));
    let extra = format!("-std={std}");
    t.db(&[("src/a.cpp", extra.as_str())]);
    t
}

/// The four stages of `t` with the transform at `transform`.
fn site_run(t: &Tree, transform: &Path) -> Stages {
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    t.run(transform, &[], "16", &dir)
}

/// A transform: `swap_arguments`, then `body` (statements of a consteval
/// function, `slip` names qualified), written to `name.cpp` of `t`.
fn site_transform(t: &Tree, name: &str, body: &str) -> PathBuf {
    let file = format!("{name}.cpp");
    t.write(
        &file,
        &format!(
            "#include <slip/meta.h>\n#define transform swap_inner\n\
             #include <../examples/swap_arguments.cpp>\n#undef transform\n\
             consteval void transform() {{\n  swap_inner();\n{body}\n}}\n"
        ),
    );
    t.path(&file)
}

/// `t`'s run was accepted by outcome through Rule S: `n` findings
/// accepted, each declared site of `sites` (`<path>:<line>:<column>`)
/// listed with the keys it accepted, and `template` the pattern named.
fn assert_site_accepted(t: &Tree, s: &Stages, n: u64, sites: &[(&str, u64)], template: &str) {
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{s:?}");
    assert!(
        s.check.has_line("tier by_outcome: strict 0, by_outcome 1, not_accepted 0"),
        "{}",
        s.check.stdout
    );
    assert_eq!(s.check.code(), Some(0), "{s:?}");
    // Section 49: one entry per site under `declared_site`, its place the
    // pre-image's path (absolute here) with line and column, and the
    // pattern among its templates.
    let section = by_outcome(t);
    let declared: Vec<(&str, u64)> = section
        .waived
        .iter()
        .filter(|w| w.cause == "declared_site")
        .map(|w| (w.kind.as_str(), w.keys))
        .collect();
    assert_eq!(declared.len(), sites.len(), "{section:?}");
    for (site, k) in sites {
        let tail = format!("/{site}");
        assert!(declared.iter().any(|(p, n)| p.ends_with(&tail) && n == k), "{site}\n{section:?}");
    }
    assert!(
        section.templates.iter().any(|x| x.name.starts_with(template)),
        "{template}\n{section:?}"
    );
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [n]);
    assert_eq!(verify_counters(t, "verify.findings.consequence"), [0]);
}

/// Section 49 (`ByOutcome`) of the one verify shard.
fn by_outcome(t: &Tree) -> slip_model::verdict::ByOutcome {
    let plans: Vec<_> =
        std::fs::read_dir(t.path("store/shards")).unwrap().flatten().map(|e| e.path()).collect();
    let shards: Vec<_> =
        std::fs::read_dir(plans[0].join("verify.1")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(shards.len(), 1, "{shards:?}");
    let shard = slip_model::Shard::from_bytes(&std::fs::read(&shards[0]).unwrap()).unwrap();
    shard.by_outcome.expect("a by_outcome section")
}

/// `t`'s run was refused: `not_verified`, status 1, nothing accepted by
/// Rule S, and `finding` printed.
fn assert_site_refused(t: &Tree, s: &Stages, finding: &str) {
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert!(s.check.has_line(finding), "{finding}\n{}", s.check.stdout);
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

/// The counter `verify.sites.refused.<reason>` of the one verify shard.
fn site_refused(t: &Tree, reason: &str) -> u64 {
    verify_counters(t, &format!("verify.sites.refused.{reason}"))[0]
}

/// The reduced shape of the case Rule S is for (a reduction of a
/// `parallelForEachError`-like helper): the declared swap is in a lambda
/// written in a function template's body, and the template is
/// instantiated with a caller's lambda type. The specialisation's
/// definition differs only inside the site.
const PARALLEL: &str = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
                        return f(g(r[0]), g(r[5]));\n}\n\
                        template <class R, class G> int each(R &&r, G g) {\n  \
                        return reduce(r, [](int a, int b) { return foo(a, b); }, g);\n}\n";
const PARALLEL_USE: &str = "int ua() {\n  int x[6] = {};\n  \
                            return lib::each(x, [](int v) { return v; });\n}\n";

/// WP-291: the reduced shape is accepted by outcome, the site listed.

// ---------------------------------------------------------------------
// Reviewer probes (WP-291 review, round 1).

/// Every `verify.sites.*` and `verify.findings.consequence` counter of the
/// one verify shard, for the probe's log.
fn sites_counters(t: &Tree) -> Vec<(String, u64)> {
    let plans: Vec<_> =
        std::fs::read_dir(t.path("store/shards")).unwrap().flatten().map(|e| e.path()).collect();
    let mut v = Vec::new();
    for e in std::fs::read_dir(plans[0].join("verify.1")).unwrap().flatten() {
        let shard = slip_model::Shard::from_bytes(&std::fs::read(e.path()).unwrap()).unwrap();
        for c in &shard.counters {
            if c.name.starts_with("verify.sites") || c.name.starts_with("verify.derived")
                || c.name == "verify.findings.consequence"
            {
                v.push((c.name.clone(), c.value));
            }
        }
    }
    v
}

fn show(tag: &str, t: &Tree, out: &Out) {
    eprintln!("== {tag}\n{}\n-- counters {:?}", out.stdout, sites_counters(t));
}

/// Not accepted by Rule S: nothing accepted, the run not verified.
fn assert_not_accepted(tag: &str, t: &Tree, out: &Out) {
    show(tag, t, out);
    assert!(!out.has_line("state verified"), "{tag}: accepted\n{}", out.stdout);
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [0], "{tag}\n{}", out.stdout);
}

const CFOO: &str = "constexpr int foo(int a, int b) { return a - b; }\n\
                    constexpr int bar(int a, int b) { return a - b; }\n\
                    template <int N> int pick() { return N; }\n";
/// Both `pick<1>` and `pick<-1>` are instantiated on both images, so no
/// derived key is one-sided (condition 5 does not fire).
const PICK_USE: &str = "int ua() { return lib::each(2) + lib::pick<1>() + lib::pick<-1>(); }\n";

/// The site's VALUE (same type, same category) selects which
/// specialisation the enclosing non-dependent call names, outside the hole.
#[test]
fn zz_r291_value_selects_specialisation_template_argument() {
    let lib = format!(
        "{CFOO}template <class T> int each(T x) {{ return pick<foo(2, 1)>() + int(x); }}\n"
    );
    let t = site_tree("zz291-targ", "c++17", &lib, PICK_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("template argument", &t, &s.check);
}

/// The same through a constexpr local: the site is the whole initializer.
#[test]
fn zz_r291_value_through_constexpr_local_selects_specialisation() {
    let lib = format!(
        "{CFOO}template <class T> int each(T x) {{\n  constexpr int n = foo(2, 1);\n  \
         return pick<n>() + int(x);\n}}\n"
    );
    let t = site_tree("zz291-local", "c++17", &lib, PICK_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("constexpr local", &t, &s.check);
}

/// The site's value is a local array's bound: the local's type changes.
#[test]
fn zz_r291_value_as_array_bound() {
    let lib = format!(
        "{CFOO}template <class T> int each(T x) {{\n  int arr[foo(2, 1) + 2] = {{}};\n  \
         return int(sizeof(arr)) + int(x);\n}}\n"
    );
    let t = site_tree("zz291-bound", "c++17", &lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("array bound", &t, &s.check);
}

/// The site's value is an `if constexpr` condition: the kept branch changes.
#[test]
fn zz_r291_value_in_if_constexpr_condition() {
    let lib = format!(
        "{CFOO}template <class T> int each(T x) {{\n  if constexpr (foo(2, 1) > 0) {{\n    \
         return 1 + int(x);\n  }} else {{\n    return 2 + int(x);\n  }}\n}}\n"
    );
    let t = site_tree("zz291-ifc", "c++17", &lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("if constexpr", &t, &s.check);
}

/// Lambda x pack (Kiln WP-5464 untested) elsewhere in the specialisation's
/// body: a generic lambda with its own pack and a fold in its body. The
/// site's lambda holds no pack.
#[test]
fn zz_r291_lambda_pack_elsewhere_in_the_body() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](auto... v) { return (0 + ... + int(v)); }(ts...);\n}\n";
    let t = site_tree("zz291-lp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("lambda x pack elsewhere", &t, &s.check);
}

/// Lambda x pack elsewhere: a lambda in a fold's operand.
#[test]
fn zz_r291_lambda_in_fold_elsewhere_in_the_body() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + (0 + ... + [&] { return int(ts); }());\n}\n";
    let t = site_tree("zz291-lf", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("lambda in fold elsewhere", &t, &s.check);
}

/// A site in a class template's default member initializer.
#[test]
fn zz_r291_default_member_initializer() {
    let lib = "template <class T> struct box {\n  int v = foo(1, 2);\n  int get() { return v; }\n  \
               T t;\n};\n";
    let t = site_tree("zz291-nsdmi", "c++17", lib, "int ua() { return lib::box<int>().get(); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("nsdmi", &t, &s.check);
}

/// Rewrite the run's edit set with every `changed` place moved by `f`
/// (pre-image coordinates), store it under its content id, and check it.
fn check_with_places(t: &Tree, s: &Stages, f: impl Fn(&mut slip_model::edits::Place)) -> Out {
    let mut set = s.set.clone();
    assert!(!set.changed.is_empty(), "{set:?}");
    for c in &mut set.changed {
        f(&mut c.place);
    }
    let bytes = set.to_bytes();
    let id = slip_model::formats::content_id(&bytes).unwrap();
    std::fs::write(t.path("store").join("edits").join(format!("{id}.edts")), &bytes).unwrap();
    let plan = t.plan();
    let id = id.to_string();
    t.slip(&["check", "--plan", &plan, "--round", "1", "--edits", &id, "--store", "store"], &[])
}

/// w8's twin, widened: the place `foo(a, b)` widened by one byte to take
/// the `;` (no node of that extent).
#[test]
fn zz_r291_place_widened_by_one_byte() {
    let t = site_tree("zz291-wide1", "c++17", PARALLEL, PARALLEL_USE);
    let pre = std::fs::read(t.path("src/lib.h")).unwrap();
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 1, &[("src/lib.h:9:46", 1)], "lib::each");
    std::fs::write(t.path("src/lib.h"), &pre).unwrap();
    let check = check_with_places(&t, &s, |p| p.hi += 1);
    assert_not_accepted("widened by one byte", &t, &check);
}

/// w8's twin, shifted left by one byte (the place takes the space before
/// `foo` and loses the `)`).
#[test]
fn zz_r291_place_shifted_left_by_one_byte() {
    let t = site_tree("zz291-shiftl", "c++17", PARALLEL, PARALLEL_USE);
    let pre = std::fs::read(t.path("src/lib.h")).unwrap();
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 1, &[("src/lib.h:9:46", 1)], "lib::each");
    std::fs::write(t.path("src/lib.h"), &pre).unwrap();
    let check = check_with_places(&t, &s, |p| {
        p.lo -= 1;
        p.hi -= 1;
    });
    assert_not_accepted("shifted left", &t, &check);
}

/// w1's shape with the place widened by hand to the enclosing node
/// `foo(a, b) + h(1)`, which also holds the undeclared `h(1)` -> `h(1L)`.
/// Fails at the PR head: the widened place is accepted by outcome and the
/// undeclared overload change sits in the hole.
#[test]
fn zz_r291_place_widened_to_the_enclosing_node() {
    let lib = "int h(int);\nint h(long);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return foo(a, b) + h(1); }, g);\n}\n";
    let t = site_tree("zz291-widenode", "c++17", lib, PARALLEL_USE);
    let x = site_transform(
        &t,
        "w1",
        "  for (slip::info e : slip::lookup(\"lib::h\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e))\n        \
         slip::replace(slip::extent_of(call), slip::text(\"h(1L)\"));",
    );
    let s = site_run(&t, &x);
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    let text = String::from_utf8(std::fs::read(t.path("src/lib.h")).unwrap()).unwrap();
    let lo = text.find("foo(a, b) + h(1)").unwrap() as u64;
    let hi = lo + "foo(a, b) + h(1)".len() as u64;
    let check = check_with_places(&t, &s, |p| {
        p.lo = lo;
        p.hi = hi;
    });
    assert_not_accepted("widened to the enclosing node", &t, &check);
}

/// Lambda x pack around the site (coordinator: unaligned until Kiln
/// WP-5464 lands): the lambda holding the site has a fold over an
/// implicitly captured pack in its body; the site's own full-expression
/// is not dependent.
#[test]
fn zz_r291_site_lambda_body_holds_a_fold() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [&](int a, int b) {\n    int r = foo(a, b);\n    \
               return r + (0 + ... + int(ts));\n  }(1, 2);\n}\n";
    let t = site_tree("zz291-lbf", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("site lambda body holds a fold", &t, &s.check);
}

/// Lambda x pack: the lambda holding the site captures a pack by name.
#[test]
fn zz_r291_site_lambda_captures_a_pack() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [ts...](int a, int b) { return foo(a, b); }(1, 2);\n}\n";
    let t = site_tree("zz291-lcp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("site lambda captures a pack", &t, &s.check);
}

/// Lambda x pack: a generic lambda with its own pack holds the site.
#[test]
fn zz_r291_site_in_a_generic_lambda_with_its_own_pack() {
    let lib = "template <class T> int each(T x) {\n  \
               return [](auto... v) { return foo(1, 2); }(x, x);\n}\n";
    let t = site_tree("zz291-glp", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_not_accepted("generic lambda with its own pack", &t, &s.check);
}

/// A generic lambda without a pack holding the site (the guard refuses
/// every generic lambda).
#[test]
fn zz_r291_site_in_a_generic_lambda() {
    let lib = "template <class T> int each(T x) {\n  \
               return [](auto v) { int r = foo(1, 2); return r; }(x);\n}\n";
    let t = site_tree("zz291-gl", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("generic lambda (no pack)", &t, &s.check);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// Control for the widened-place finding: the same undeclared `h(1)` ->
/// `h(1L)` beside the declared swap, in a NON-template function. No Rule S
/// is involved: what does the entity-level exemption of the declared
/// changed key do with an undeclared edit in the same entity?
#[test]
fn zz_r291_control_undeclared_edit_beside_a_declared_one_in_a_plain_function() {
    let lib = "int h(int);\nint h(long);\ninline int k(int a, int b) { return foo(a, b) + h(1); }\n";
    let t = site_tree("zz291-plain", "c++17", lib, "int ua() { return lib::k(1, 2); }\n");
    let x = site_transform(
        &t,
        "w1",
        "  for (slip::info e : slip::lookup(\"lib::h\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e))\n        \
         slip::replace(slip::extent_of(call), slip::text(\"h(1L)\"));",
    );
    let s = site_run(&t, &x);
    show("plain-function control", &t, &s.check);
    let after = std::fs::read_to_string(t.path("src/lib.h")).unwrap();
    eprintln!("-- lib.h after apply:\n{after}");
    assert!(after.contains("bar(b, a) + h(1L)"), "{after}");
    assert!(s.check.has_line("state verified"), "{}", s.check.stdout);
}
