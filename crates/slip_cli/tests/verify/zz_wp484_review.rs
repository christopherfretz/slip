//! Review probes for WP-484: more prototype shapes through migrate + verify.
//! Each shape: migrate (closed world), the right image must be the plain
//! rename and verify `verified`; each wrong twin (one `acme::Tag` respelled
//! `other::Tag`) that still compiles must be `not_verified`.
use super::*;

fn shape(name: &str, body: &str) -> Vec<String> {
    let source = format!(
        "namespace other {{ struct Tag {{}}; }}\nnamespace legacy {{\nstruct Tag {{}};\nint choose(int);\n{body}\n}}\n"
    );
    shape_src(name, &source)
}

fn shape_src(name: &str, source: &str) -> Vec<String> {
    let mut notes = Vec::new();
    let f = Fixture::new(&format!("zz484-{name}"));
    f.write("s/main.cpp", source);
    f.db(&["main.cpp"]);
    let mut cmd = proc::program(SLIP);
    cmd.current_dir(&f.root).env("SLIP_HARNESS", "1").args([
        "migrate", "run", "--db", "cdb.json", "--owned", "s", "--from", "legacy", "--to", "acme",
        "--store", "run", "--vfs", "vfs.json", "--summary", "summary.json", "--declared", "d.decl",
        "--placement-assumptions", "--closed-world", "-j", "1",
    ]);
    let ran = run_bounded(cmd);
    if ran.code() != Some(0) {
        notes.push(format!("{name}: FAIL migrate exit {:?}: {}", ran.code(), ran.stderr_lines().join(" | ")));
        return notes;
    }
    let read = |n| json::parse(&std::fs::read(f.path(n)).unwrap()).unwrap();
    let summary = read("summary.json");
    let stop = str_at(&summary, "stop_reason").to_string();
    let state = str_at(&summary, "plan_state").to_string();
    let vfs = read("vfs.json");
    let roots = get(&vfs, "roots").as_array().unwrap().clone();
    if roots.is_empty() {
        notes.push(format!("{name}: FAIL no image (stop {stop}, plan {state})"));
        return notes;
    }
    let file = &get(&roots[0], "contents").as_array().unwrap()[0];
    let right = std::fs::read_to_string(f.path(str_at(file, "external-contents"))).unwrap();
    let expect = source.replace("legacy", "acme");
    if right != expect {
        notes.push(format!("{name}: NOTE image differs from plain rename (stop {stop}):\n{right}"));
    }
    let plan = f.parse();
    let mut paths = Vec::new();
    let mut args = image(&f, &mut paths);
    args.extend(["--declared", "d.decl"]);
    let compiles = |src: &str| {
        let path = f.write("post/main.cpp", src);
        let mut clang = oracle::oracle().compile();
        clang.args(["-std=c++17", "-fsyntax-only"]).arg(path);
        run_bounded(clang).code() == Some(0)
    };
    if !compiles(&right) {
        notes.push(format!("{name}: FAIL right image does not compile"));
        return notes;
    }
    let (out, report) = f.verify_report(&plan, &args);
    let v = str_at(&report, "verdict").to_string(); let _ = &out;
    notes.push(format!("{name}: stop {stop} plan {state}; right image verdict {v} states {:?}", states(&report)));
    if v != "verified" {
        notes.push(format!("{name}: FAIL right image not verified: {:?}", groups(&report)));
    }
    for (i, (lo, token)) in right.match_indices("acme::Tag").enumerate() {
        let mut wrong = right.clone();
        wrong.replace_range(lo..lo + token.len(), "other::Tag");
        if !compiles(&wrong) {
            notes.push(format!("{name}: twin {i} does not compile (skipped)"));
            continue;
        }
        let (out, report) = f.verify_report(&plan, &args);
        let v = str_at(&report, "verdict").to_string(); let _ = &out;
        let g = groups(&report);
        notes.push(format!("{name}: twin {i} verdict {v} groups {g:?}"));
        if v == "verified" {
            notes.push(format!("{name}: FAIL WRONG twin {i} verified:\n{wrong}"));
        }
    }
    notes
}

fn report(notes: Vec<String>) {
    for n in &notes {
        eprintln!("ZZ {n}");
    }
    assert!(!notes.iter().any(|n| n.contains(": FAIL")), "{notes:#?}");
}

#[test]
fn zz484_overloads() {
    report(shape("overloads", "template<class T> void ov(void (*)(legacy::Tag, decltype(choose(T{}))));\ntemplate<class T> void ov(int, void (*)(legacy::Tag, decltype(choose(T{}))));\ninline void ov2(void (*)(legacy::Tag));\ninline void ov2(int, void (*)(legacy::Tag));"));
}

#[test]
fn zz484_lambda_param() {
    report(shape("lambda", "inline auto lam = [](void (*)(legacy::Tag)) {};\ntemplate<class T> void withlam() { auto l = [](void (*)(legacy::Tag, decltype(choose(T{})))) {}; (void)l; }\ntemplate<class T, class P = void (*)(void (*)(legacy::Tag, decltype(choose(T{}))))> struct DefNest {};\ninline auto glam = [] { return [](void (*)(legacy::Tag)) {}; };"));
}

#[test]
fn zz484_typedef_alias_param() {
    report(shape("typedef", "typedef void (*CbT)(legacy::Tag);\nusing CbA = void (*)(legacy::Tag);\ninline void useT(CbT) {}\ninline void useA(CbA) {}\ntemplate<class T> using CbD = void (*)(legacy::Tag, decltype(choose(T{})));\ntemplate<class T> void useD(CbD<T>);"));
}

#[test]
fn zz484_block_scope_fn() {
    report(shape("blockfn", "inline void outer() { void inner(void (*)(legacy::Tag)); }\ntemplate<class T> void touter() { void tinner(void (*)(legacy::Tag, decltype(choose(T{})))); }"));
}

#[test]
fn zz484_field_catch_partial() {
    report(shape("misc", "struct Field { void (*cb)(legacy::Tag); };\ninline void h() { try {} catch (void (*)(legacy::Tag)) {} }\ntemplate<class F> struct traits;\ntemplate<class R> struct traits<R (*)(legacy::Tag)> {};"));
}

#[test]
fn zz484_explicit_inst_outside() {
    let src = "namespace other { struct Tag {}; }\nnamespace legacy {\nstruct Tag {};\ntemplate<class T> void hi(void (*)(T)) {}\ntemplate<class T> struct Box { void put(void (*)(legacy::Tag)) {} };\n}\ntemplate void legacy::hi<void (*)(legacy::Tag)>(void (*)(void (*)(legacy::Tag)));\ntemplate struct legacy::Box<void (*)(legacy::Tag)>;\n";
    report(shape_src("explinst", src));
}
