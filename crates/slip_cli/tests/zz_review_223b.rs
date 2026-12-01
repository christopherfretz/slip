//! Review 223 b probes (re-check of WP-223 FR1 + Part 2). Not for merge.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use slip_exec::store::{Access, Store};
use slip_model::declared::{Declared, ExistingOpening};
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::{Digest, Phase, Plan, Shard};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Fx {
    root: PathBuf,
}

impl Fx {
    fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            common::work_root().join(format!("zz-r223b-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        Self { root }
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
    fn db(&self, entries: &[(&str, &str)]) -> PathBuf {
        let dir = js(self.root.to_str().unwrap());
        let items: Vec<String> = entries
            .iter()
            .map(|(f, c)| {
                format!("{{\"directory\": {dir}, \"file\": {}, \"command\": {}}}", js(f), js(c))
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")))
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

fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn hexline(stdout: &[u8], prefix: &str) -> Digest {
    let t = String::from_utf8_lossy(stdout);
    let l = t.lines().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("{t}"));
    let hex = l[prefix.len()..].split_whitespace().next().unwrap();
    let mut b = [0u8; 32];
    for (i, slot) in b.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    Digest(b)
}

fn findings(rep: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = std::fs::read(rep) else { return vec![] };
    let v = slip_model::json::parse(&bytes).unwrap();
    v.get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(slip_model::json::Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|g| {
            let f = |k: &str| {
                g.get(k).and_then(slip_model::json::Value::as_str).unwrap_or_default().to_owned()
            };
            (f("kind"), f("name"))
        })
        .collect()
}

/// clang 19: compile `tu` in `dir` with `flags` to an executable, run it, and
/// return (exit code, sorted `_ZN` symbols defined).
fn clang(dir: &Path, tu: &str, flags: &[&str]) -> (i32, String) {
    let exe = dir.join(format!("{}.exe", tu.replace('/', "_")));
    let out = Command::new("clang++-19")
        .arg("-std=c++20")
        .args(flags)
        .arg(tu)
        .arg("-o")
        .arg(&exe)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "clang rejected {}/{tu}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let code = Command::new(&exe).status().unwrap().code().unwrap_or(-1);
    let nm = Command::new("llvm-nm-19").arg("--defined-only").arg(&exe).output().unwrap();
    let mut syms: Vec<String> = String::from_utf8_lossy(&nm.stdout)
        .lines()
        .filter_map(|l| l.split_whitespace().nth(2).map(str::to_owned))
        .filter(|n| n.starts_with("_ZN"))
        .collect();
    syms.sort();
    (code, syms.join(" "))
}

struct Run {
    code: Option<i32>,
    found: Vec<(String, String)>,
    decl: Declared,
    stderr: String,
}

/// parse --owned -> declare (text) -> verify. `hand` adds hand-built
/// openings (no enumerate) after `declare`; `tamper` edits the store
/// between declare and verify.
fn run(
    fx: &Fx,
    tag: &str,
    db: &Path,
    pre: &Path,
    post: &Path,
    decl_text: &str,
    hand: Option<Vec<ExistingOpening>>,
    tamper: &dyn Fn(&Store, &Digest, &Plan),
) -> Run {
    let store = fx.path(&format!("store-{tag}"));
    let p = fx.slip(&["parse", "--db", s(db), "--store", s(&store), "--owned", s(pre)]);
    assert_eq!(p.status.code(), Some(0), "{tag} parse {}", String::from_utf8_lossy(&p.stderr));
    let plan_id = hexline(&p.stdout, "plan ");
    let plan_s = plan_id.to_string();
    let txt = fx.write(&format!("d-{tag}.txt"), decl_text);
    let dp = fx.path(&format!("{tag}.decl"));
    let d = fx.slip(&[
        "declare", "--plan", &plan_s, "--from", s(&txt), "--out", s(&dp), "--owned", s(pre),
        "--root", s(pre), "--post", s(post), "--store", s(&store),
    ]);
    assert_eq!(d.status.code(), Some(0), "{tag} declare {}", String::from_utf8_lossy(&d.stderr));
    let mut decl = Declared::from_bytes(&std::fs::read(&dp).unwrap()).unwrap();
    if let Some(h) = hand {
        decl = decl.with_existing_openings(h).unwrap();
        std::fs::write(&dp, decl.to_bytes()).unwrap();
    }
    {
        let st = Store::open(&store, Access::Shared).unwrap();
        let plan = Plan::from_bytes(&st.read_plan(&plan_id).unwrap().unwrap()).unwrap();
        tamper(&st, &plan_id, &plan);
    }
    let rep = fx.path(&format!("rep-{tag}.json"));
    let v = fx.slip(&[
        "verify", "--plan", &plan_s, "--declared", s(&dp), "--root", s(pre), "--post", s(post),
        "--store", s(&store), "--findings", "100", "--locate", "100", "--report", s(&rep),
    ]);
    let r = Run {
        code: v.status.code(),
        found: findings(&rep),
        decl,
        stderr: String::from_utf8_lossy(&v.stderr).into_owned(),
    };
    eprintln!(
        "[{tag}] verify exit {:?}; openings {}; findings {:?}; stderr: {}",
        r.code,
        r.decl.existing_openings().len(),
        r.found,
        r.stderr.lines().take(4).collect::<Vec<_>>().join(" | ")
    );
    r
}

fn none(_: &Store, _: &Digest, _: &Plan) {}

const EN: &str = "relocate legacy => :: acme\nenumerate\n";

fn acme_key() -> Digest {
    Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
    }
    .id()
}

// ---------------------------------------------------------------- Q1 V hunt

/// V1: the empty opening is deleted; the moved block opens acme in the same
/// file (a different opening). Correct image: verified is right.
#[test]
fn zz_v1_opening_replaced_in_same_file() {
    let fx = Fx::new("v1");
    fx.write("pre/f.h", "#pragma once\nnamespace acme {}\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("post/f.h", "#pragma once\nnamespace acme { inline int f() { return 1; } }\n");
    fx.write("pre/a.cpp", "#include \"f.h\"\nint u() { return legacy::f(); }\nint main() { return u(); }\n");
    fx.write("post/a.cpp", "#include \"f.h\"\nint u() { return acme::f(); }\nint main() { return u(); }\n");
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang pre {:?} post {:?}", clang(&pre, "a.cpp", &["-I."]), clang(&post, "a.cpp", &["-I."]));
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
    let r = run(&fx, "v1", &db, &pre, &post, EN, None, &none);
    eprintln!("V1 result {:?}", r.code);
}

/// V2: the opening moves to another file (F loses it, G gains the block).
#[test]
fn zz_v2_opening_moved_to_other_file() {
    let fx = Fx::new("v2");
    fx.write("pre/f.h", "#pragma once\nnamespace acme {}\n");
    fx.write("post/f.h", "#pragma once\n");
    fx.write("pre/g.h", "#pragma once\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("post/g.h", "#pragma once\nnamespace acme { inline int f() { return 1; } }\n");
    fx.write("pre/a.cpp", "#include \"f.h\"\n#include \"g.h\"\nint u() { return legacy::f(); }\nint main() { return u(); }\n");
    fx.write("post/a.cpp", "#include \"f.h\"\n#include \"g.h\"\nint u() { return acme::f(); }\nint main() { return u(); }\n");
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang pre {:?} post {:?}", clang(&pre, "a.cpp", &["-I."]), clang(&post, "a.cpp", &["-I."]));
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
    let r = run(&fx, "v2", &db, &pre, &post, EN, None, &none);
    eprintln!("V2 result {:?}", r.code);
    // Pins spec §2.1: the post must open n in F itself (kills M3: post file pairing dropped).
    assert_eq!(r.code, Some(1), "V2: entry applied though the post opens acme only in g.h");
}

/// V3: the opening is put under another condition (X -> Y); two observers.
#[test]
fn zz_v3_opening_under_other_condition() {
    let fx = Fx::new("v3");
    fx.write("pre/f.h", "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("post/f.h", "#pragma once\n#ifdef Y\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n");
    for d in ["pre", "post"] {
        let call = if d == "pre" { "legacy" } else { "acme" };
        fx.write(&format!("{d}/a.cpp"), &format!("#include \"f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
        fx.write(&format!("{d}/b.cpp"), &format!("#include \"f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
    }
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang a pre {:?} post {:?}", clang(&pre, "a.cpp", &["-I.", "-DX"]), clang(&post, "a.cpp", &["-I.", "-DX"]));
    eprintln!("clang b pre {:?} post {:?}", clang(&pre, "b.cpp", &["-I.", "-DY"]), clang(&post, "b.cpp", &["-I.", "-DY"]));
    let db = fx.db(&[
        ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
        ("pre/b.cpp", "clang++ -std=c++20 -Ipre -DY -c pre/b.cpp"),
    ]);
    let r = run(&fx, "v3", &db, &pre, &post, EN, None, &none);
    eprintln!("V3 result {:?}", r.code);
}

/// V4 (wrong image): the existing empty opening is followed by a
/// using-directive; moving `f(int)` into acme makes `f(0)` pick it over
/// `::f(long)`. Runtime: pre 2, post 1. Verify must reject.
#[test]
fn zz_v4_using_directive_hijack_wrong_image() {
    let fx = Fx::new("v4");
    fx.write("pre/a.cpp", "namespace acme {}\nnamespace legacy { inline int f(int) { return 1; } }\nint f(long) { return 2; }\nusing namespace acme;\nint u() { return f(0); }\nint w() { return legacy::f(0); }\nint main() { return u(); }\n");
    fx.write("post/a.cpp", "namespace acme {}\nnamespace acme { inline int f(int) { return 1; } }\nint f(long) { return 2; }\nusing namespace acme;\nint u() { return f(0); }\nint w() { return acme::f(0); }\nint main() { return u(); }\n");
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    let (cp, cq) = (clang(&pre, "a.cpp", &[]), clang(&post, "a.cpp", &[]));
    eprintln!("clang pre {cp:?} post {cq:?}");
    assert_ne!(cp.0, cq.0, "the post must be a wrong image");
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let r = run(&fx, "v4", &db, &pre, &post, EN, None, &none);
    assert_eq!(r.decl.existing_openings().len(), 1, "entry must be present for the probe to bite");
    assert_ne!(r.code, Some(0), "V: wrong image verified");
}

/// V4b: the same, the directive written as `using namespace legacy;` ->
/// `using namespace acme;` with the empty opening (correct image), to see
/// whether a staying acme makes the directive a false reject.
#[test]
fn zz_v4b_using_directive_respelled_correct_image() {
    let fx = Fx::new("v4b");
    fx.write("pre/a.cpp", "namespace acme {}\nnamespace legacy { inline int f(int) { return 1; } }\nusing namespace legacy;\nint u() { return f(0); }\nint main() { return u(); }\n");
    fx.write("post/a.cpp", "namespace acme {}\nnamespace acme { inline int f(int) { return 1; } }\nusing namespace acme;\nint u() { return f(0); }\nint main() { return u(); }\n");
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang pre {:?} post {:?}", clang(&pre, "a.cpp", &[]), clang(&post, "a.cpp", &[]));
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let r = run(&fx, "v4b", &db, &pre, &post, EN, None, &none);
    eprintln!("V4b result {:?}", r.code);
    // Control: populated acme (existing via enumerate), same directive shape.
    let fy = Fx::new("v4b-pop");
    fy.write("pre/a.cpp", "namespace acme { inline int g() { return 7; } }\nnamespace legacy { inline int f(int) { return 1; } }\nusing namespace legacy;\nint u() { return f(0) + acme::g(); }\nint main() { return u(); }\n");
    fy.write("post/a.cpp", "namespace acme { inline int g() { return 7; } }\nnamespace acme { inline int f(int) { return 1; } }\nusing namespace acme;\nint u() { return f(0) + acme::g(); }\nint main() { return u(); }\n");
    let (pre, post) = (fy.path("pre"), fy.path("post"));
    eprintln!("clang pop pre {:?} post {:?}", clang(&pre, "a.cpp", &[]), clang(&post, "a.cpp", &[]));
    let db = fy.db(&[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let r = run(&fy, "v4b-pop", &db, &pre, &post, EN, None, &none);
    eprintln!("V4b populated control result {:?}", r.code);
}

/// V5: inline destination. Pre `namespace outer { inline namespace acme {} }`;
/// good post keeps it inline; bad post drops the inline opening and reopens
/// `acme` non-inline. Rule `legacy => outer::acme`.
#[test]
fn zz_v5_inline_destination() {
    let fx = Fx::new("v5");
    let pre = "namespace outer { inline namespace acme {} }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f(); }\nint main() { return u(); }\n";
    let good = "namespace outer { inline namespace acme {} }\nnamespace outer { namespace acme { inline int f() { return 1; } } }\nint u() { return outer::acme::f(); }\nint main() { return u(); }\n";
    let bad = "namespace outer { namespace acme { inline int f() { return 1; } } }\nint u() { return outer::acme::f(); }\nint main() { return u(); }\n";
    fx.write("pre/a.cpp", pre);
    fx.write("good/a.cpp", good);
    fx.write("bad/a.cpp", bad);
    let (p, g, b) = (fx.path("pre"), fx.path("good"), fx.path("bad"));
    eprintln!("clang pre {:?} good {:?} bad {:?}", clang(&p, "a.cpp", &[]), clang(&g, "a.cpp", &[]), clang(&b, "a.cpp", &[]));
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let t = "relocate legacy => outer :: acme\nenumerate\n";
    let rg = run(&fx, "v5g", &db, &p, &g, t, None, &none);
    let rb = run(&fx, "v5b", &db, &p, &b, t, None, &none);
    eprintln!("V5 good {:?} bad {:?}", rg.code, rb.code);
    assert_ne!(rb.code, Some(0), "V: inline-ness lost verified");
}

/// V6: alias to the existing empty destination; the post respells the call
/// through the alias (correct), and a bad post re-points the alias.
#[test]
fn zz_v6_alias() {
    let fx = Fx::new("v6");
    let pre = "namespace acme {}\nnamespace other { inline int f() { return 9; } }\nnamespace A = acme;\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f(); }\nint main() { return u(); }\n";
    let good = "namespace acme {}\nnamespace other { inline int f() { return 9; } }\nnamespace A = acme;\nnamespace acme { inline int f() { return 1; } }\nint u() { return A::f(); }\nint main() { return u(); }\n";
    let bad = "namespace acme {}\nnamespace other { inline int f() { return 9; } }\nnamespace A = other;\nnamespace acme { inline int f() { return 1; } }\nint u() { return A::f(); }\nint main() { return u(); }\n";
    fx.write("pre/a.cpp", pre);
    fx.write("good/a.cpp", good);
    fx.write("bad/a.cpp", bad);
    let (p, g, b) = (fx.path("pre"), fx.path("good"), fx.path("bad"));
    eprintln!("clang pre {:?} good {:?} bad {:?}", clang(&p, "a.cpp", &[]), clang(&g, "a.cpp", &[]), clang(&b, "a.cpp", &[]));
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let rg = run(&fx, "v6g", &db, &p, &g, EN, None, &none);
    let rb = run(&fx, "v6b", &db, &p, &b, EN, None, &none);
    eprintln!("V6 good {:?} bad {:?}", rg.code, rb.code);
    assert_ne!(rb.code, Some(0), "V: re-pointed alias verified");
}

/// V7: acme reopened (empty) in two headers; the post drops one header's
/// opening and moves the block into the other. Second observer includes
/// only the header that loses its opening.
#[test]
fn zz_v7_reopened_in_two_headers() {
    let fx = Fx::new("v7");
    fx.write("pre/h1.h", "#pragma once\nnamespace acme {}\n");
    fx.write("pre/h2.h", "#pragma once\nnamespace acme {}\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("post/h1.h", "#pragma once\n");
    fx.write("post/h2.h", "#pragma once\nnamespace acme {}\nnamespace acme { inline int f() { return 1; } }\n");
    for d in ["pre", "post"] {
        let call = if d == "pre" { "legacy" } else { "acme" };
        fx.write(&format!("{d}/a.cpp"), &format!("#include \"h1.h\"\n#include \"h2.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
        fx.write(&format!("{d}/b.cpp"), "#include \"h1.h\"\nint main() { return 0; }\n");
    }
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang a {:?} {:?}", clang(&pre, "a.cpp", &["-I."]), clang(&post, "a.cpp", &["-I."]));
    let db = fx.db(&[
        ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
        ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
    ]);
    let r = run(&fx, "v7", &db, &pre, &post, EN, None, &none);
    eprintln!("V7 result {:?} (b loses its only acme opening: acme gone in b; must not verify)", r.code);
    assert_ne!(r.code, Some(0), "V: b.cpp lost namespace acme yet verified");
}

/// V8: Part 2's flipped K3 test, with clang proof (nm + runtime) and slip.
#[test]
fn zz_v8_k3_flipped_clang_proof() {
    let fx = Fx::new("v8");
    let pre = "namespace acme { inline int d() { return 3; } }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::d(); }\nint main() { return u(); }\n";
    let post = "namespace acme { inline int d() { return 3; } }\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::d(); }\nint main() { return u(); }\n";
    fx.write("pre/a.cpp", pre);
    fx.write("post/a.cpp", post);
    let (p, q) = (fx.path("pre"), fx.path("post"));
    let (cp, cq) = (clang(&p, "a.cpp", &["-O0"]), clang(&q, "a.cpp", &["-O0"]));
    eprintln!("K3 clang pre {cp:?} post {cq:?}");
    assert_eq!(cp.0, 4);
    assert_eq!(cq.0, 4);
    assert!(cp.1.contains("_ZN6legacy1fEv") && cq.1.contains("_ZN4acme1fEv"));
    let db = fx.db(&[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let r = run(&fx, "v8", &db, &p, &q, EN, None, &none);
    assert_eq!(r.code, Some(0));
}

// ------------------------------------------------------- Q2 WA1 class

/// W1: one TU includes the same header twice (no guard) under different
/// macros; the first inclusion opens acme (empty), the second holds legacy.
#[test]
fn zz_w1_same_header_twice_different_macros() {
    let fx = Fx::new("w1");
    fx.write("pre/f.h", "#ifdef X\nnamespace acme {}\n#else\nnamespace legacy { inline int f() { return 1; } }\n#endif\n");
    fx.write("post/f.h", "#ifdef X\nnamespace acme {}\n#else\nnamespace acme { inline int f() { return 1; } }\n#endif\n");
    for d in ["pre", "post"] {
        let call = if d == "pre" { "legacy" } else { "acme" };
        fx.write(&format!("{d}/a.cpp"), &format!("#define X\n#include \"f.h\"\n#undef X\n#include \"f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
        fx.write(&format!("{d}/b.cpp"), &format!("#include \"f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
    }
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang a {:?} {:?}", clang(&pre, "a.cpp", &["-I."]), clang(&post, "a.cpp", &["-I."]));
    eprintln!("clang b {:?} {:?}", clang(&pre, "b.cpp", &["-I."]), clang(&post, "b.cpp", &["-I."]));
    let db = fx.db(&[
        ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
        ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
    ]);
    let r = run(&fx, "w1", &db, &pre, &post, EN, None, &none);
    eprintln!("W1 result {:?}", r.code);
    // Control: the same DECL with the entries stripped.
    let r0 = run(&fx, "w1-0", &db, &pre, &post, EN, Some(vec![]), &none);
    eprintln!("W1 stripped control {:?}", r0.code);
}

/// W2: `#pragma once` vs include guards: b.cpp includes the header once
/// without X, defines X, includes it again (skipped). Same with a guard.
#[test]
fn zz_w2_pragma_once_vs_guard() {
    for (tag, open, close) in [
        ("w2-once", "#pragma once\n", ""),
        ("w2-guard", "#ifndef F_H\n#define F_H\n", "#endif\n"),
    ] {
        let fx = Fx::new(tag);
        fx.write("pre/f.h", &format!("{open}#ifdef X\nnamespace acme {{}}\n#endif\nnamespace legacy {{ inline int f() {{ return 1; }} }}\n{close}"));
        fx.write("post/f.h", &format!("{open}#ifdef X\nnamespace acme {{}}\n#endif\nnamespace acme {{ inline int f() {{ return 1; }} }}\n{close}"));
        for d in ["pre", "post"] {
            let call = if d == "pre" { "legacy" } else { "acme" };
            fx.write(&format!("{d}/a.cpp"), &format!("#define X\n#include \"f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
            fx.write(&format!("{d}/b.cpp"), &format!("#include \"f.h\"\n#define X\n#include \"f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
        }
        let (pre, post) = (fx.path("pre"), fx.path("post"));
        eprintln!("{tag} clang b {:?} {:?}", clang(&pre, "b.cpp", &["-I."]), clang(&post, "b.cpp", &["-I."]));
        let db = fx.db(&[
            ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
        ]);
        let r = run(&fx, tag, &db, &pre, &post, EN, None, &none);
        assert_eq!(r.code, Some(0), "{tag}: correct migration rejected: {:?}", r.found);
    }
}

/// W3: the header reached through two paths (a symlinked directory) in one
/// observer; the opening is conditional, the other observer lacks it.
#[test]
fn zz_w3_symlinked_header() {
    let fx = Fx::new("w3");
    fx.write("pre/inc/f.h", "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("post/inc/f.h", "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n");
    for d in ["pre", "post"] {
        std::os::unix::fs::symlink("inc", fx.path(&format!("{d}/link"))).unwrap();
        let call = if d == "pre" { "legacy" } else { "acme" };
        fx.write(&format!("{d}/a.cpp"), &format!("#include \"link/f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
        fx.write(&format!("{d}/b.cpp"), &format!("#include \"inc/f.h\"\nint u() {{ return {call}::f(); }}\nint main() {{ return u(); }}\n"));
    }
    let (pre, post) = (fx.path("pre"), fx.path("post"));
    eprintln!("clang a {:?} {:?}", clang(&pre, "a.cpp", &["-I.", "-DX"]), clang(&post, "a.cpp", &["-I.", "-DX"]));
    let db = fx.db(&[
        ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
        ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
    ]);
    let r = run(&fx, "w3", &db, &pre, &post, EN, None, &none);
    eprintln!("W3 result {:?}", r.code);
}

// ------------------------------------------------------- Q3 fail-closed

fn wb2(fx: &Fx) -> (PathBuf, PathBuf, PathBuf) {
    fx.write("pre/a.cpp", "namespace acme {}\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f(); }\n");
    fx.write("post/a.cpp", "namespace acme {}\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f(); }\n");
    fx.write("pre/b.cpp", "namespace legacy { inline int g() { return 2; } }\nint v() { return legacy::g(); }\n");
    fx.write("post/b.cpp", "namespace acme { inline int g() { return 2; } }\nint v() { return acme::g(); }\n");
    let db = fx.db(&[
        ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
        ("pre/b.cpp", "clang++ -std=c++20 -c pre/b.cpp"),
    ]);
    (fx.path("pre"), fx.path("post"), db)
}

fn obs_of<'p>(plan: &'p Plan, file: &str) -> &'p slip_model::Observer {
    plan.observers
        .iter()
        .find(|o| String::from_utf8_lossy(&o.main.path).ends_with(file))
        .unwrap_or_else(|| panic!("no observer {file}"))
}

fn edit_shard(st: &Store, pid: &Digest, obs: &slip_model::Observer, f: &dyn Fn(&mut Shard)) {
    let mut sh = Shard::from_bytes(&st.read_shard(pid, Phase::Map, 0, &obs.id).unwrap().unwrap()).unwrap();
    f(&mut sh);
    st.publish_shard(pid, Phase::Map, 0, &obs.id, &sh.to_bytes()).unwrap();
}

#[test]
fn zz_q3_tampered_section_43() {
    let fx = Fx::new("q3");
    let (pre, post, db) = wb2(&fx);
    let hand = || {
        Some(vec![ExistingOpening {
            key: acme_key(),
            file: pre.join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
        }])
    };
    let plain = "relocate legacy => :: acme\n";
    let base = run(&fx, "base", &db, &pre, &post, plain, hand(), &none);
    assert_eq!(base.code, Some(0), "baseline hand-built entry must verify");
    let stripped = run(&fx, "stripped", &db, &pre, &post, plain, None, &none);
    assert_ne!(stripped.code, Some(0), "control without the entry must not verify");

    let cases: Vec<(&str, Box<dyn Fn(&Store, &Digest, &Plan)>)> = vec![
        ("wrong-digest", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            edit_shard(st, pid, obs_of(plan, "a.cpp"), &|sh| {
                sh.owned_lists.as_mut().unwrap().files = Digest([7; 32]);
            });
        })),
        ("no-43", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            edit_shard(st, pid, obs_of(plan, "a.cpp"), &|sh| sh.owned_lists = None);
        })),
        ("empty-lists", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            edit_shard(st, pid, obs_of(plan, "a.cpp"), &|sh| sh.owned_lists.as_mut().unwrap().lists.clear());
        })),
        ("incomplete", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            edit_shard(st, pid, obs_of(plan, "a.cpp"), &|sh| {
                sh.counters.push(slip_model::Counter { name: "map.owned.incomplete".into(), value: 1 });
                sh.counters.sort_by(|a, b| a.name.cmp(&b.name));
            });
        })),
        ("missing-blob", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            let o = obs_of(plan, "a.cpp");
            let sh = Shard::from_bytes(&st.read_shard(pid, Phase::Map, 0, &o.id).unwrap().unwrap()).unwrap();
            for b in &sh.owned_lists.as_ref().unwrap().lists {
                std::fs::remove_file(st.blob_path(b)).unwrap();
            }
        })),
        ("truncated-blob", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            let o = obs_of(plan, "a.cpp");
            let sh = Shard::from_bytes(&st.read_shard(pid, Phase::Map, 0, &o.id).unwrap().unwrap()).unwrap();
            for b in &sh.owned_lists.as_ref().unwrap().lists {
                let p = st.blob_path(b);
                let bytes = std::fs::read(&p).unwrap();
                std::fs::write(&p, &bytes[..bytes.len() / 2]).unwrap();
            }
        })),
        ("undecodable-blob", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            let g = st.publish_blob(b"garbage").unwrap();
            edit_shard(st, pid, obs_of(plan, "a.cpp"), &|sh| sh.owned_lists.as_mut().unwrap().lists = vec![g]);
        })),
        ("graft-b-lists", Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
            let ob = obs_of(plan, "b.cpp");
            let shb = Shard::from_bytes(&st.read_shard(pid, Phase::Map, 0, &ob.id).unwrap().unwrap()).unwrap();
            let l = shb.owned_lists.clone();
            edit_shard(st, pid, obs_of(plan, "a.cpp"), &|sh| sh.owned_lists = l.clone());
        })),
    ];
    let mut table = String::new();
    for (tag, t) in &cases {
        let r = run(&fx, tag, &db, &pre, &post, plain, hand(), t.as_ref());
        table.push_str(&format!("{tag}: exit {:?}\n", r.code));
        assert_ne!(r.code, Some(0), "{tag}: tampered section 43 verified");
    }
    eprintln!("Q3 table\n{table}");
}
