//! zz_ probes of the WP-144 PR 2c review (untracked; deleted at the end).
use slip_cli::declare::{finish, read, resolve_with};
use slip_digest::records::{Facts, facts, records};
use slip_digest::{Detail, Input, Options, Output};
use slip_model::Digest;
use slip_model::declared::ExistingLocal;
use slip_model::digests::Group;
use slip_model::keys::RuleTable;
use slip_model::verdict::FindingKind;
use slip_verify::{Exemptions, compare_groups};

fn with_files<R: Send>(
    files: &[(&str, &str)],
    main: &str,
    ro: &[&str],
    f: impl FnOnce(&Input<'_>, slip_digest::ReadOnly<'_>) -> R + Send,
) -> R {
    let snippet = slip_kiln::snippet::Snippet { files, main, include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None };
    let ro: Vec<Vec<u8>> = ro.iter().map(|s| format!("/case/{s}").into_bytes()).collect();
    let (r, errors) = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> = p
            .sm
            .file_ids()
            .map(|f| p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default())
            .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let sp = |file: slip_kiln::kiln::source::FileId| {
                        paths.get(file.index()).cloned().unwrap_or_default()
                    };
                    let own = slip_model::transform::Ownership {
                        owned: vec![b"/case".to_vec()],
                        readonly: ro.clone(),
                        rebuilt: vec![],
                    };
                    let input = Input { ast, sm, subject_path: &sp };
                    let rof = slip_digest::ReadOnlyFiles::new(Some(&own), input.sm, input.subject_path);
                    let rd = if ro.is_empty() {
                        slip_digest::ReadOnly::NO_FILE
                    } else {
                        slip_digest::ReadOnly::files(&rof)
                    };
                    f(&input, rd)
                })
                .expect("a thread for the walk")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{main}");
    r
}

fn digest_files(
    files: &[(&str, &str)],
    main: &str,
    ro: &[&str],
    rules: &RuleTable,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
) -> Output {
    with_files(files, main, ro, |i, rd| {
        slip_digest::digest(
            i,
            &Options {
                rules,
                read_only: if rules.is_empty() { slip_digest::ReadOnly::EVERY_FILE } else { rd },
                existing,
                existing_local,
                detail: Detail::All,
                names: true,
                rule_use: !rules.is_empty(),
            },
        )
    })
}

fn named_findings(pre: &Output, post: &Output, ex: &Exemptions) -> Vec<(FindingKind, String)> {
    let p: Vec<&Group> = pre.digests.groups.iter().collect();
    let q: Vec<&Group> = post.digests.groups.iter().collect();
    let c = compare_groups(&p, &q, ex).expect("groups compare");
    let name = |k: Option<Digest>| {
        let find = |o: &Output| o.names.iter().find(|(n, _)| Some(*n) == k).map(|(_, s)| s.clone());
        find(pre).or_else(|| find(post)).unwrap_or_default()
    };
    c.findings.iter().map(|f| (f.kind, name(f.key))).collect()
}

type Recs = (Vec<slip_digest::records::Record>, Facts, Vec<slip_digest::records::Record>);

fn recs_of(pre: &[(&str, &str)], post: &[(&str, &str)], mains: &[&str], ro: &[&str]) -> Recs {
    let empty = RuleTable::empty();
    let (mut pre_recs, mut pre_facts) = (Vec::new(), Facts::default());
    for main in mains {
        let (r, f) = with_files(pre, main, ro, |i, rd| {
            (records(i, &empty, slip_digest::ReadOnly::EVERY_FILE, &[], &[]).expect("records"), facts(i, rd))
        });
        pre_recs.extend(r);
        pre_facts.merge(f);
    }
    let mut post_recs = Vec::new();
    for main in mains {
        post_recs.extend(with_files(post, main, ro, |i, _| {
            records(i, &empty, slip_digest::ReadOnly::EVERY_FILE, &[], &[]).expect("records")
        }));
    }
    (pre_recs, pre_facts, post_recs)
}

/// Verify loop on a `Declared`; prints findings per observer.
fn verify_declared(tag: &str, pre: &[(&str, &str)], post: &[(&str, &str)], mains: &[&str], ro: &[&str], declared: &slip_model::declared::Declared) {
    let empty = RuleTable::empty();
    let mut all = Vec::new();
    for main in mains {
        let pre_out = digest_files(pre, main, ro, &empty, &[], &[]);
        let post_out = digest_files(post, main, ro, declared.rules(), declared.existing(), declared.existing_local());
        let f = named_findings(&pre_out, &post_out, &Exemptions::from_declared(declared));
        eprintln!("  [{main}] findings {f:?} existing_use {:?}", post_out.existing_use);
        all.extend(f);
    }
    eprintln!("  ZZRESULT {tag}: {}", if all.is_empty() { "EQUAL".to_owned() } else { format!("{} findings", all.len()) });
}

/// The declare loop, then each observer compared.
fn case(tag: &str, pre: &[(&str, &str)], post: &[(&str, &str)], mains: &[&str], ro: &[&str], text: &str) {
    eprintln!("==== ZZ {tag}\n{text}");
    let lines = read(text).unwrap();
    let (pre_recs, pre_facts, post_recs) = recs_of(pre, post, mains, ro);
    let resolved = match resolve_with(&lines, &pre_recs, &post_recs, &pre_facts) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("  ZZRESULT {tag}: declare error: {e}");
            return;
        }
    };
    let declared = match finish(&lines, resolved, &[]) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("  ZZRESULT {tag}: finish error: {e}");
            return;
        }
    };
    eprintln!("  declare OK: existing {} existing_local {}", declared.existing().len(), declared.existing_local().len());
    verify_declared(tag, pre, post, mains, ro, &declared);
}

/// Rules from `text` (no `existing` lines), then `existing` forced by name
/// from the pre records, bypassing declare's `existing` checks.
fn case_forced(tag: &str, pre: &[(&str, &str)], post: &[(&str, &str)], mains: &[&str], ro: &[&str], text: &str, names: &[&str]) {
    eprintln!("==== ZZ {tag} (forced existing {names:?})\n{text}");
    let lines = read(text).unwrap();
    let (pre_recs, pre_facts, post_recs) = recs_of(pre, post, mains, ro);
    let mut resolved = resolve_with(&lines, &pre_recs, &post_recs, &pre_facts).expect("rules resolve");
    let mut ids: Vec<Digest> = names
        .iter()
        .map(|n| pre_recs.iter().find(|r| r.name == *n).unwrap_or_else(|| panic!("no record {n}")).id)
        .collect();
    ids.sort();
    ids.dedup();
    resolved.existing = ids;
    let declared = finish(&lines, resolved, &[]).expect("finish");
    verify_declared(tag, pre, post, mains, ro, &declared);
}

/// Declare only: each `text`, Ok or the error.
fn declare_only(tag: &str, recs: &Recs, text: &str) {
    let lines = read(text).unwrap();
    match resolve_with(&lines, &recs.0, &recs.2, &recs.1) {
        Ok(r) => eprintln!("  ZZDECL {tag}: {text:?} -> OK existing {} local {}", r.existing.len(), r.existing_local.len()),
        Err(e) => eprintln!("  ZZDECL {tag}: {text:?} -> ERR {e}"),
    }
}

#[test]
fn zz_s_a() {
    // SA1: inline namespace on the target chain.
    let pre_t = "namespace acme { inline namespace v1 { int a() { return 0; } } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a(); }\n";
    let post_t = "namespace acme { inline namespace v1 { int a() { return 0; } namespace inner { int g() { return 1; } } } }\nint u() { return acme::inner::g() + acme::a(); }\n";
    let r = recs_of(&[("t.cpp", pre_t)], &[("t.cpp", post_t)], &["t.cpp"], &[]);
    for x in r.0.iter().chain(&r.2) { if x.name.contains("acme") { eprintln!("  rec {} {:?}", x.name, x.kind); } }
    declare_only("SA1", &r, "relocate legacy => acme::v1 :: inner\nexisting acme\n");
    declare_only("SA1", &r, "relocate legacy => acme::v1 :: inner\nexisting acme::v1\n");
    declare_only("SA1", &r, "existing acme::v1\nrelocate legacy => acme::v1 :: inner\n");
    declare_only("SA1", &r, "relocate legacy => acme :: inner\nexisting acme::v1\n");

    // SA2: alias as the target's parent.
    let post_t2 = "namespace acme { int a() { return 0; } namespace inner { int g() { return 1; } } }\nnamespace al = acme;\nint u() { return acme::inner::g() + acme::a(); }\n";
    let pre_t2 = "namespace acme { int a() { return 0; } }\nnamespace al = acme;\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a(); }\n";
    case("SA2-alias-parent", &[("t.cpp", pre_t2)], &[("t.cpp", post_t2)], &["t.cpp"], &[],
        "relocate legacy => al :: inner\nexisting acme\n");
    case("SA2-alias-parent-noexisting", &[("t.cpp", pre_t2)], &[("t.cpp", post_t2)], &["t.cpp"], &[],
        "relocate legacy => al :: inner\n");

    // SA3: nested target, post-only middle.
    let pre_t3 = "namespace acme { int a() { return 0; } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a(); }\n";
    let post_t3 = "namespace acme { int a() { return 0; } namespace inner { namespace x { int g() { return 1; } } } }\nint u() { return acme::inner::x::g() + acme::a(); }\n";
    let r3 = recs_of(&[("t.cpp", pre_t3)], &[("t.cpp", post_t3)], &["t.cpp"], &[]);
    declare_only("SA3", &r3, "relocate legacy => acme::inner :: x\nexisting acme\n");
    declare_only("SA3", &r3, "existing acme\nrelocate legacy => acme::inner :: x\n");

    // SA4: two rules, only the second under the listed namespace.
    let pre_t4 = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace legacy { int g() { return 2; } }\nnamespace legacy2 { int h() { return 3; } }\nint u() { return acme::newlib::x() + legacy::g() + legacy2::h(); }\n";
    let post_t4 = "namespace acme { namespace newlib { int x() { return 1; } namespace sub { int h() { return 3; } } } int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::g() + acme::newlib::sub::h(); }\n";
    let r4 = recs_of(&[("t.cpp", pre_t4)], &[("t.cpp", post_t4)], &["t.cpp"], &[]);
    declare_only("SA4", &r4, "relocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\nexisting acme::newlib\n");
    declare_only("SA4", &r4, "existing acme::newlib\nrelocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\n");

    // SA5: to_parent under the listed namespace (over-refusal?).
    let pre_t5 = "namespace acme { namespace newlib { int x() { return 1; } namespace old { int h() { return 3; } } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::newlib::old::h() + legacy::g(); }\n";
    let post_t5 = "namespace acme { namespace newlib { int x() { return 1; } } int g() { return 2; } }\nnamespace moved { int h() { return 3; } }\nint u() { return acme::newlib::x() + moved::h() + acme::g(); }\n";
    let rules5 = "relocate legacy => :: acme\nrelocate acme::newlib::old => :: moved\n";
    case("SA5-to-parent-declare", &[("t.cpp", pre_t5)], &[("t.cpp", post_t5)], &["t.cpp"], &[],
        &format!("{rules5}existing acme::newlib\n"));
    case_forced("SA5-to-parent-forced", &[("t.cpp", pre_t5)], &[("t.cpp", post_t5)], &["t.cpp"], &[], rules5, &["acme::newlib"]);
    case("SA5-to-parent-control-noexisting", &[("t.cpp", pre_t5)], &[("t.cpp", post_t5)], &["t.cpp"], &[], rules5);

    // SA5b: the PR's own fixture shape on real sources: `relocate acme::old => :: moved` + `existing acme`.
    let pre_t5b = "namespace acme { int a() { return 0; } namespace old { int h() { return 3; } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::a() + acme::old::h() + legacy::g(); }\n";
    let post_t5b = "namespace acme { int a() { return 0; } }\nnamespace other { int g() { return 2; } }\nnamespace moved { int h() { return 3; } }\nint u() { return acme::a() + moved::h() + other::g(); }\n";
    let rules5b = "relocate legacy => :: other\nrelocate acme::old => :: moved\n";
    case("SA5b-declare", &[("t.cpp", pre_t5b)], &[("t.cpp", post_t5b)], &["t.cpp"], &[], &format!("{rules5b}existing acme\n"));
    case_forced("SA5b-forced", &[("t.cpp", pre_t5b)], &[("t.cpp", post_t5b)], &["t.cpp"], &[], rules5b, &["acme"]);

    // SA6: descendant receives moved members (09/ruling: a finding at verify).
    let pre_t6 = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace legacy { namespace newlib { int g() { return 2; } } }\n";
    let post_t6 = "namespace acme { namespace newlib { int x() { return 1; } int g() { return 2; } } }\n";
    case("SA6-receives-moved", &[("t.cpp", pre_t6)], &[("t.cpp", post_t6)], &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::newlib\n");

    // SA7: the main case: `existing acme::newlib` with `relocate legacy => :: acme`.
    let pre_t7 = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::newlib::x() + legacy::g(); }\n";
    let post_t7 = "namespace acme { namespace newlib { int x() { return 1; } } int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::g(); }\n";
    case("SA7-main", &[("t.cpp", pre_t7)], &[("t.cpp", post_t7)], &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::newlib\n");
    case("SA7-main-rev", &[("t.cpp", pre_t7)], &[("t.cpp", post_t7)], &["t.cpp"], &[], "existing acme::newlib\nrelocate legacy => :: acme\n");
    // SA7b: sibling target `acme :: inner` with `existing acme::newlib`.
    let post_t7b = "namespace acme { namespace newlib { int x() { return 1; } } namespace inner { int g() { return 2; } } }\nint u() { return acme::newlib::x() + acme::inner::g(); }\n";
    case("SA7b-sibling", &[("t.cpp", pre_t7)], &[("t.cpp", post_t7b)], &["t.cpp"], &[], "relocate legacy => acme :: inner\nexisting acme::newlib\n");
    // SA7c: an inline namespace listed whole, target its parent.
    let pre_t7c = "namespace acme { inline namespace v1 { int x() { return 1; } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::x() + legacy::g(); }\n";
    let post_t7c = "namespace acme { inline namespace v1 { int x() { return 1; } } int g() { return 2; } }\nint u() { return acme::x() + acme::g(); }\n";
    case("SA7c-inline-listed", &[("t.cpp", pre_t7c)], &[("t.cpp", post_t7c)], &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::v1\n");

    // SA8: a rename inside the listed namespace (target under it).
    let pre_t8 = "namespace acme { namespace newlib { int x() { return 1; } int y() { return 4; } } }\nnamespace legacy { int g() { return 2; } }\n";
    let post_t8 = "namespace acme { namespace newlib { int x() { return 1; } int z() { return 4; } } int g() { return 2; } }\n";
    let r8 = recs_of(&[("t.cpp", pre_t8)], &[("t.cpp", post_t8)], &["t.cpp"], &[]);
    declare_only("SA8", &r8, "relocate legacy => :: acme\nrelocate acme::newlib::y() => acme::newlib :: z\nexisting acme::newlib\n");
    declare_only("SA8", &r8, "relocate legacy => :: acme\nrelocate acme::newlib::y() => acme::newlib :: z\nexisting acme\n");
}

#[test]
fn zz_p5() {
    let src = "namespace acme {\n\
      struct C {\n\
        int m();\n\
        static int s;\n\
        template <class T> int tm(T);\n\
        enum class E { A, B };\n\
        struct Inner { int im(); enum class F { X }; };\n\
        using CA = int;\n\
        friend int fr(C);\n\
      };\n\
      enum class SE { P, Q };\n\
      enum UE { U1, U2 };\n\
      using Al = int;\n\
      typedef int Td;\n\
      template <class T> struct X {};\n\
      template <> struct X<int> {};\n\
      template <class T> int vt = 0;\n\
      template <class T> concept Co = true;\n\
      extern \"C\" int cf();\n\
      static union { int au; int bu; };\n\
      int f() { struct L { int lm() { return 0; } }; return 0; }\n\
      int fr(C);\n\
    }\n\
    int glob();\n";
    let pre_t = format!("{src}namespace legacy {{ int g(); }}\n");
    let post_t = format!("{src}namespace acme {{ int g(); }}\n");
    let pre = [("t.cpp", pre_t.as_str())];
    let post = [("t.cpp", post_t.as_str())];
    let r = recs_of(&pre, &post, &["t.cpp"], &[]);
    let mut names = Vec::new();
    for x in &r.0 {
        if x.name.contains("legacy") { continue; }
        eprintln!("  rec {} {:?} key={:?} local={}", x.name, x.kind, x.key.as_ref().map(|k| (k.kind, k.parent)), x.local);
        if !names.contains(&x.name) { names.push(x.name.clone()); }
    }
    let declared_rules = "relocate legacy => :: acme\n";
    for n in &names {
        let text = format!("{declared_rules}existing {n}\n");
        declare_only("P5", &r, &text);
        let lines = read(&text).unwrap();
        if let Ok(res) = resolve_with(&lines, &r.0, &r.2, &r.1) {
            let d = finish(&lines, res, &[]).expect("finish");
            let out = digest_files(&post, "t.cpp", &[], d.rules(), d.existing(), d.existing_local());
            eprintln!("  ZZUSE {n}: existing_use {:?}", out.existing_use);
        }
    }
}

#[test]
fn zz_s_c() {
    let a = "namespace acme { const int k = 1; }\nnamespace legacy { int g() { return 1; } }\nint ua() { return acme::k + legacy::g(); }\n";
    let b = "namespace acme { extern const int k; }\nint ub() { return acme::k; }\n";
    let c = "namespace acme { const int k = 1; }\nint uc() { return acme::k; }\n";
    let files = [("a.cpp", a), ("b.cpp", b), ("c.cpp", c)];
    for mains in [["a.cpp", "b.cpp", "c.cpp"], ["b.cpp", "a.cpp", "c.cpp"], ["b.cpp", "c.cpp", "a.cpp"], ["a.cpp", "c.cpp", "b.cpp"], ["c.cpp", "a.cpp", "b.cpp"]] {
        let r = recs_of(&files, &files, &mains, &[]);
        for x in &r.0 { if x.name == "acme::k" { eprintln!("  rec[{mains:?}] local={} files={:?}", x.local, x.files.len()); } }
        declare_only(&format!("SC {mains:?}"), &r, "relocate legacy => :: acme\nexisting acme::k\n");
        declare_only(&format!("SC {mains:?}"), &r, "existing acme::k\nrelocate legacy => :: acme\n");
    }
}

#[test]
fn zz_s_b() {
    let pre_t = "namespace acme { int a(); struct C { int m(); }; namespace newlib { int x(); } }\nnamespace legacy { int g(); }\n";
    let r = recs_of(&[("t.cpp", pre_t)], &[("t.cpp", pre_t)], &["t.cpp"], &[]);
    for text in [
        "existing acme::C::m()\nchanged nothing\nrelocate legacy => :: acme\n",
        "relocate legacy => :: acme\nchanged nothing\nexisting acme\n",
        "relocate legacy => :: acme\nexisting acme\nchanged nothing\n",
        "existing acme::newlib\nexisting acme\nrelocate legacy => :: acme\nchanged nothing\n",
        "existing acme\nexisting acme::newlib\nrelocate legacy => :: acme\nexisting acme::newlib\n",
        "existing acme::a()\nrelocate nothing::f => acme :: f\n",
        "existing acme::a()\nrelocate legacy::g() => acme :: g\nrelocate legacy::g() => acme :: g\n",
        "existing acme::a()\nrelocate legacy => :: acme\nrelocate legacy => :: acme2\n",
        "existing acme\nrelocate legacy => :: acme\nrelocate legacy => :: acme2\n",
        "created nothing\nrelocate legacy => :: acme\nexisting acme\n",
        "existing acme::C::m()\nexisting acme::C::m()\n",
    ] {
        declare_only("SB", &r, text);
    }
}

/// Declare `text` (may hold `existing` lines), then add forced program-wide
/// ids by name, bypassing declare's checks for those names only.
fn case_plus(tag: &str, pre: &[(&str, &str)], post: &[(&str, &str)], mains: &[&str], text: &str, names: &[&str]) {
    eprintln!("==== ZZ {tag} (plus forced {names:?})\n{text}");
    let lines = read(text).unwrap();
    let (pre_recs, pre_facts, post_recs) = recs_of(pre, post, mains, &[]);
    let mut resolved = resolve_with(&lines, &pre_recs, &post_recs, &pre_facts).expect("declare ok");
    for n in names {
        resolved.existing.push(pre_recs.iter().find(|r| r.name == *n).unwrap_or_else(|| panic!("no record {n}")).id);
    }
    resolved.existing.sort();
    resolved.existing.dedup();
    let declared = finish(&lines, resolved, &[]).expect("finish");
    verify_declared(tag, pre, post, mains, &[], &declared);
}

#[test]
fn zz_p5_anon_union() {
    let pre_t = "namespace acme { static union { int au; int bu; }; int a() { return au; } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a(); }\n";
    let post_t = "namespace acme { static union { int au; int bu; }; int a() { return au; } int g() { return 1; } }\nint u() { return acme::g() + acme::a(); }\n";
    let pre = [("t.cpp", pre_t)];
    let post = [("t.cpp", post_t)];
    let base = "relocate legacy => :: acme\nexisting acme::a()\nexisting acme::(anonymous union for au)\nexisting acme::(object of (anonymous union for au))\n";
    case("AU-declarable", &pre, &post, &["t.cpp"], &[], base);
    case("AU-declare-au", &pre, &post, &["t.cpp"], &[], &format!("{base}existing acme::au\n"));
    case_plus("AU-forced-au-bu", &pre, &post, &["t.cpp"], base, &["acme::au", "acme::bu"]);
    case("AU-control-whole", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\n");
}
