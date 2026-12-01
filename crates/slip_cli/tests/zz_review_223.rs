//! Review-223 probes (not for landing).

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use slip_model::declared::{Declared, ExistingOpening};
use slip_model::keys::{Key, KeyKind, Name, Parent};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Fx {
    root: PathBuf,
}

impl Fx {
    fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            common::work_root().join(format!("zz-review-223-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self { root: std::fs::canonicalize(&root).unwrap() }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
    fn slip(&self, args: &[&str]) -> Output {
        Command::new(SLIP).args(args).current_dir(&self.root).output().unwrap()
    }
}

impl Drop for Fx {
    fn drop(&mut self) {
        if std::env::var_os("ZZ_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn hex_line(out: &[u8], prefix: &str) -> String {
    let t = String::from_utf8_lossy(out);
    t.lines().find_map(|l| l.strip_prefix(prefix)).unwrap().trim().to_owned()
}

fn findings(rep: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = std::fs::read(rep) else { return vec![("<no report>".into(), String::new())] };
    let v = slip_model::json::parse(&bytes).unwrap();
    v.get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(slip_model::json::Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|g| {
            let s = |k: &str| {
                g.get(k).and_then(slip_model::json::Value::as_str).unwrap_or_default().to_owned()
            };
            (s("kind"), s("name"))
        })
        .collect()
}

struct Run {
    plan: String,
    store: PathBuf,
    pre: PathBuf,
}

/// Writes `pre/<f>` and `post/<f>`, a db with `tus` (relative to pre), parses.
fn setup(fx: &Fx, pre_files: &[(&str, &str)], post_files: &[(&str, &str)], tus: &[(&str, &str)], ro: Option<&str>) -> Run {
    for (f, t) in pre_files {
        fx.write(&format!("pre/{f}"), t);
    }
    for (f, t) in post_files {
        fx.write(&format!("post/{f}"), t);
    }
    let dir = fx.root.to_str().unwrap().to_owned();
    let items: Vec<String> = tus
        .iter()
        .map(|(f, flags)| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"pre/{f}\", \"command\": \"clang++ -std=c++20 {flags} -c pre/{f}\"}}"
            )
        })
        .collect();
    let db = fx.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    let store = fx.path("store");
    let pre = fx.path("pre");
    let mut args = vec!["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)];
    let rop;
    if let Some(r) = ro {
        rop = fx.path(&format!("pre/{r}"));
        args.extend(["--readonly", s(&rop)]);
    }
    let p = fx.slip(&args);
    assert!(p.status.success(), "parse: {}", String::from_utf8_lossy(&p.stderr));
    Run { plan: hex_line(&p.stdout, "plan "), store, pre }
}

fn declare(fx: &Fx, r: &Run, tag: &str, text: &str, ro: Option<&str>) -> (PathBuf, String) {
    let txt = fx.write(&format!("{tag}.txt"), text);
    let out = fx.path(&format!("{tag}.decl"));
    let rev = fx.path(&format!("{tag}.rev"));
    let post = fx.path("post");
    let mut args = vec![
        "declare", "--plan", &r.plan, "--from", s(&txt), "--out", s(&out), "--existing-list", s(&rev),
        "--owned", s(&r.pre), "--root", s(&r.pre), "--post", s(&post), "--store", s(&r.store),
    ];
    let rop;
    if let Some(x) = ro {
        rop = fx.path(&format!("pre/{x}"));
        args.extend(["--readonly", s(&rop)]);
    }
    let d = fx.slip(&args);
    let msg = format!(
        "declare {tag}: code {:?}\n{}{}\nreview:\n{}",
        d.status.code(),
        String::from_utf8_lossy(&d.stdout),
        String::from_utf8_lossy(&d.stderr),
        std::fs::read_to_string(&rev).unwrap_or_default()
    );
    (out, msg)
}

fn verify(fx: &Fx, r: &Run, tag: &str, decl: &Path, post_dir: &str) -> (Option<i32>, Vec<(String, String)>, String) {
    let rep = fx.path(&format!("rep-{tag}.json"));
    let post = fx.path(post_dir);
    let v = fx.slip(&[
        "verify", "--plan", &r.plan, "--declared", s(decl), "--root", s(&r.pre), "--post", s(&post),
        "--store", s(&r.store), "--findings", "100", "--locate", "100", "--report", s(&rep),
    ]);
    (v.status.code(), findings(&rep), format!("{}{}", String::from_utf8_lossy(&v.stdout), String::from_utf8_lossy(&v.stderr)))
}

fn show(tag: &str, x: &(Option<i32>, Vec<(String, String)>, String)) {
    eprintln!("=== {tag}: exit {:?} findings {:?}", x.0, x.1);
    if std::env::var_os("ZZ_VERBOSE").is_some() {
        eprintln!("{}", x.2);
    }
}

fn openings_of(decl: &Path) -> Vec<(String, String)> {
    let d = Declared::from_bytes(&std::fs::read(decl).unwrap()).unwrap();
    d.existing_openings()
        .iter()
        .map(|o| (o.key.to_string()[..16].to_owned(), String::from_utf8_lossy(&o.file).into_owned()))
        .collect()
}

fn ns_key(names: &[&str]) -> slip_model::Digest {
    let mut parent = Parent::Root;
    let mut id = None;
    for n in names {
        let k = Key { kind: KeyKind::Namespace, parent, name: Name::Identifier(n.as_bytes().to_vec()), disc: None };
        let i = k.id();
        parent = Parent::Unit(i);
        id = Some(i);
    }
    id.unwrap()
}

fn with_openings(fx: &Fx, base: &Path, tag: &str, ops: Vec<ExistingOpening>) -> PathBuf {
    let d = Declared::from_bytes(&std::fs::read(base).unwrap()).unwrap();
    let d = d.with_existing_openings(ops).unwrap();
    let p = fx.path(&format!("{tag}.decl"));
    std::fs::write(&p, d.to_bytes()).unwrap();
    p
}

/// (v) a moved entity landing in an EMPTY inline namespace of the
/// destination: `acme::v1::f` (mangles `_ZN4acme2v11fEv`) instead of
/// `acme::f` (`_ZN4acme1fEv`).
#[test]
fn zz_v_inline_landing() {
    let fx = Fx::new("inline");
    let pre = "namespace acme { inline namespace v1 {} }\nnamespace legacy { int f() { return 1; } }\nint u() { return legacy::f(); }\n";
    let good = "namespace acme { inline namespace v1 {} }\nnamespace acme { int f() { return 1; } }\nint u() { return acme::f(); }\n";
    let bad = "namespace acme { inline namespace v1 { int f() { return 1; } } }\nint u() { return acme::f(); }\n";
    fx.write("postbad/a.cpp", bad);
    let r = setup(&fx, &[("a.cpp", pre)], &[("a.cpp", good)], &[("a.cpp", "")], None);
    let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
    eprintln!("{msg}\nopenings {:?}", openings_of(&d));
    show("inline good", &verify(&fx, &r, "good", &d, "post"));
    show("inline bad (f in acme::v1)", &verify(&fx, &r, "bad", &d, "postbad"));
}

/// (i) header F (`acme.h`) holds the empty opening, included by a.cpp and
/// b.cpp; the transform writes the moved block INTO F. b.cpp's `f(0)`
/// switches from `::f(long)` to `acme::f(int)` via its `using namespace acme`.
#[test]
fn zz_i_moved_into_shared_header() {
    let fx = Fx::new("into-f");
    let pre_h = "#pragma once\nnamespace acme {}\n";
    let post_h = "#pragma once\nnamespace acme { inline int f(int) { return 1; } }\n";
    let pre_a = "#include \"acme.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nint ua() { return legacy::f(0); }\n";
    let post_a = "#include \"acme.h\"\nint ua() { return acme::f(0); }\n";
    let b = "#include \"acme.h\"\nusing namespace acme;\nint f(long) { return 7; }\nint ub() { return f(0); }\n";
    let r = setup(
        &fx,
        &[("acme.h", pre_h), ("a.cpp", pre_a), ("b.cpp", b)],
        &[("acme.h", post_h), ("a.cpp", post_a), ("b.cpp", b)],
        &[("a.cpp", ""), ("b.cpp", "")],
        None,
    );
    let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
    eprintln!("{msg}\nopenings {:?}", openings_of(&d));
    show("moved into F (b's f(0) changes callee)", &verify(&fx, &r, "v", &d, "post"));
}

/// (ii) B1a variant: two TUs, each with an empty `acme {}`; each moves an
/// external-linkage `x` from a different source namespace onto `acme::x`
/// (duplicate symbol at link). Also run without the empty openings.
#[test]
fn zz_ii_two_sources_onto_one_x() {
    for with_empty in [true, false] {
        let fx = Fx::new("b1a-two");
        let e = if with_empty { "namespace acme {}\n" } else { "" };
        let pre_a = format!("{e}namespace legacy {{ int x() {{ return 1; }} }}\n");
        let pre_b = format!("{e}namespace old {{ int x() {{ return 2; }} }}\n");
        let post_a = format!("{e}namespace acme {{ int x() {{ return 1; }} }}\n");
        let post_b = format!("{e}namespace acme {{ int x() {{ return 2; }} }}\n");
        let r = setup(
            &fx,
            &[("a.cpp", &pre_a), ("b.cpp", &pre_b)],
            &[("a.cpp", &post_a), ("b.cpp", &post_b)],
            &[("a.cpp", ""), ("b.cpp", "")],
            None,
        );
        let (d, msg) =
            declare(&fx, &r, "d", "relocate legacy => :: acme\nrelocate old => :: acme\nenumerate\n", None);
        eprintln!("with_empty={with_empty}\n{msg}\nopenings {:?}", openings_of_maybe(&d));
        if d.exists() {
            show(&format!("two sources onto acme::x (empty={with_empty})"), &verify(&fx, &r, "v", &d, "post"));
        }
    }
}

fn openings_of_maybe(d: &Path) -> Vec<(String, String)> {
    if d.exists() { openings_of(d) } else { vec![] }
}

/// (ii) B1a variant with a read-only definition of acme::x in b's TU.
#[test]
fn zz_ii_readonly_x_in_other_tu() {
    for with_empty in [true, false] {
        let fx = Fx::new("b1a-ro");
        let e = if with_empty { "namespace acme {}\n" } else { "" };
        let dep = "#pragma once\nnamespace acme { int x(); }\n";
        let pre_a = format!("{e}namespace legacy {{ int x() {{ return 1; }} }}\n");
        let post_a = format!("{e}namespace acme {{ int x() {{ return 1; }} }}\n");
        let b = format!("#include \"dep/x.h\"\n{e}int ub() {{ return acme::x(); }}\n");
        let r = setup(
            &fx,
            &[("dep/x.h", dep), ("a.cpp", &pre_a), ("b.cpp", &b)],
            &[("dep/x.h", dep), ("a.cpp", &post_a), ("b.cpp", &b)],
            &[("a.cpp", ""), ("b.cpp", "")],
            Some("dep"),
        );
        let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", Some("dep"));
        eprintln!("with_empty={with_empty}\n{msg}\nopenings {:?}", openings_of_maybe(&d));
        if d.exists() {
            show(&format!("ro acme::x in b (empty={with_empty})"), &verify(&fx, &r, "v", &d, "post"));
        }
    }
}

/// (iii) the opening in F is populated in observer a (`-DX`) and empty in b.
#[test]
fn zz_iii_empty_in_one_populated_in_other() {
    let fx = Fx::new("cond");
    let h = "#pragma once\nnamespace acme {\n#ifdef X\ninline int y() { return 5; }\n#endif\n}\n";
    let pre_a = "#include \"acme.h\"\nnamespace legacy { inline int f() { return 1; } }\n";
    let post_a = "#include \"acme.h\"\nnamespace acme { inline int f() { return 1; } }\n";
    let pre_b = "#include \"acme.h\"\nnamespace legacy { inline int g() { return 2; } }\n";
    let post_b = "#include \"acme.h\"\nnamespace acme { inline int g() { return 2; } }\n";
    let r = setup(
        &fx,
        &[("acme.h", h), ("a.cpp", pre_a), ("b.cpp", pre_b)],
        &[("acme.h", h), ("a.cpp", post_a), ("b.cpp", post_b)],
        &[("a.cpp", "-DX"), ("b.cpp", "")],
        None,
    );
    let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
    eprintln!("{msg}\nopenings {:?}", openings_of(&d));
    show("cond populated/empty", &verify(&fx, &r, "v", &d, "post"));
}

/// (iv) opening made by a macro; and an opening in F under `#ifdef X`
/// with the moved block written into F unconditionally (b has no X).
#[test]
fn zz_iv_macro_and_conditional() {
    {
        let fx = Fx::new("macro");
        let m = "#pragma once\n#define OPEN_ACME namespace acme {\n#define CLOSE }\n";
        let pre_a = "#include \"m.h\"\nOPEN_ACME CLOSE\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_a = "#include \"m.h\"\nOPEN_ACME CLOSE\nnamespace acme { inline int f() { return 1; } }\n";
        let r = setup(&fx, &[("m.h", m), ("a.cpp", pre_a)], &[("m.h", m), ("a.cpp", post_a)], &[("a.cpp", "")], None);
        let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
        eprintln!("{msg}\nopenings {:?}", openings_of(&d));
        show("macro opening", &verify(&fx, &r, "v", &d, "post"));
    }
    {
        let fx = Fx::new("cond-into-f");
        let pre_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
        let pre_a = "#include \"f.h\"\nint ua() { return legacy::f(); }\n";
        let post_a = "#include \"f.h\"\nint ua() { return acme::f(); }\n";
        let r = setup(
            &fx,
            &[("f.h", pre_h), ("a.cpp", pre_a), ("b.cpp", pre_a)],
            &[("f.h", post_h), ("a.cpp", post_a), ("b.cpp", post_a)],
            &[("a.cpp", "-DX"), ("b.cpp", "")],
            None,
        );
        let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
        eprintln!("{msg}\nopenings {:?}", openings_of(&d));
        show("cond opening, moved into F", &verify(&fx, &r, "v", &d, "post"));
        // Control: the same DECL with no existing_openings (DECL before WP-223).
        let none = with_openings(&fx, &d, "none", vec![]);
        show("cond opening, moved into F, no openings", &verify(&fx, &r, "none", &none, "post"));
    }
}

/// (vi) hand-made (past `declare`) entries for namespaces no rule targets,
/// and for the rule's source; (vii) a stale entry: the pre-image has no
/// opening of acme in the listed file at all.
#[test]
fn zz_vi_vii_hand_and_stale() {
    let fx = Fx::new("hand");
    let pre_a = "namespace other {}\nnamespace legacy { inline int f() { return 1; } }\nnamespace other { inline int g() { return legacy::f(); } }\n";
    // The post leaves an empty `legacy {}` behind and an empty acme {} in a.cpp.
    let post_a = "namespace other {}\nnamespace legacy {}\nnamespace acme { inline int f() { return 1; } }\nnamespace other { inline int g() { return acme::f(); } }\n";
    let r = setup(&fx, &[("a.cpp", pre_a)], &[("a.cpp", post_a)], &[("a.cpp", "")], None);
    let (d, msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
    eprintln!("{msg}\nopenings {:?}", openings_of_maybe(&d));
    show("baseline", &verify(&fx, &r, "base", &d, "post"));
    let file = r.pre.join("a.cpp").to_str().unwrap().as_bytes().to_vec();
    let mut ops = vec![
        ExistingOpening { key: ns_key(&["other"]), file: file.clone() },
        ExistingOpening { key: ns_key(&["legacy"]), file: file.clone() },
        ExistingOpening { key: ns_key(&["acme"]), file: file.clone() },
    ];
    ops.sort_by(|a, b| (a.key, &a.file).cmp(&(b.key, &b.file)));
    for (i, o) in ops.iter().enumerate() {
        let one = with_openings(&fx, &d, &format!("one{i}"), vec![o.clone()]);
        show(&format!("hand entry {}", &o.key.to_string()[..16]), &verify(&fx, &r, &format!("one{i}"), &one, "post"));
    }
    eprintln!("keys: other {} legacy {} acme {}", ns_key(&["other"]), ns_key(&["legacy"]), ns_key(&["acme"]));
}

/// M7 hunt: references to an empty pre-existing destination.
#[test]
fn zz_m7_references_to_empty_destination() {
    let shapes = [
        ("alias", "namespace A = acme;\n"),
        ("udir-fn", "int w() { using namespace acme; return 0; }\n"),
        ("udir-ns", "namespace other { using namespace acme; }\n"),
        ("nested", "namespace acme { namespace in {} }\nnamespace B = acme::in;\n"),
    ];
    for (tag, extra) in shapes {
        let fx = Fx::new(tag);
        let pre = format!("namespace acme {{}}\nnamespace legacy {{ inline int f() {{ return 1; }} }}\n{extra}int u() {{ return legacy::f(); }}\n");
        let post = format!("namespace acme {{}}\nnamespace acme {{ inline int f() {{ return 1; }} }}\n{extra}int u() {{ return acme::f(); }}\n");
        let r = setup(&fx, &[("a.cpp", &pre)], &[("a.cpp", &post)], &[("a.cpp", "")], None);
        let (d, _msg) = declare(&fx, &r, "d", "relocate legacy => :: acme\nenumerate\n", None);
        eprintln!("{tag} openings {}", openings_of(&d).len());
        show(&format!("m7 {tag}"), &verify(&fx, &r, "v", &d, "post"));
    }
}
