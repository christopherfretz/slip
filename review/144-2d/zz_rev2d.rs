//! zz_ probes of the WP-144 PR 2c FR1 re-check (untracked; deleted at the end).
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
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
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


/// Prints every pre record (but `legacy`) with its key, then declares
/// `relocate legacy => :: acme` + `existing <name>` for each name, printing
/// OK/ERR and, when OK, whether the walk used the entry.
fn p5_scan(tag: &str, src: &str, filter: &[&str]) {
    eprintln!("==== ZZ {tag}");
    let pre_t = format!("{src}namespace legacy {{ int g(); }}\n");
    let post_t = format!("{src}namespace acme {{ int g(); }}\n");
    let pre = [("t.cpp", pre_t.as_str())];
    let post = [("t.cpp", post_t.as_str())];
    let r = recs_of(&pre, &post, &["t.cpp"], &[]);
    let kind_of = |id: slip_model::Digest| r.0.iter().find(|x| x.id == id).map(|x| (x.name.clone(), x.kind));
    let mut names = Vec::new();
    for x in &r.0 {
        if x.name.contains("legacy") || (!filter.is_empty() && !filter.iter().any(|f| x.name.contains(f))) {
            continue;
        }
        let pk = x.key.as_ref().map(|k| match k.parent {
            slip_model::keys::Parent::Unit(p) => format!("Unit({:?})", kind_of(p)),
            other => format!("{other:?}"),
        });
        eprintln!("  rec {} {:?} key={:?} parent={pk:?} local={}", x.name, x.kind, x.key.as_ref().map(|k| k.kind), x.local);
        if !names.contains(&x.name) {
            names.push(x.name.clone());
        }
    }
    for n in &names {
        let text = format!("relocate legacy => :: acme\nexisting {n}\n");
        declare_only(tag, &r, &text);
        let lines = read(&text).unwrap();
        if let Ok(res) = resolve_with(&lines, &r.0, &r.2, &r.1) {
            let d = finish(&lines, res, &[]).expect("finish");
            let out = digest_files(&post, "t.cpp", &[], d.rules(), d.existing(), d.existing_local());
            eprintln!("  ZZUSE {tag} {n}: existing_use {:?}", out.existing_use);
        }
    }
}

#[test]
fn zz_mf1() {
    // Re-run of the first review's anonymous-union probe.
    let pre_t = "namespace acme { static union { int au; int bu; }; int a() { return au; } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a(); }\n";
    let post_t = "namespace acme { static union { int au; int bu; }; int a() { return au; } int g() { return 1; } }\nint u() { return acme::g() + acme::a(); }\n";
    let pre = [("t.cpp", pre_t)];
    let post = [("t.cpp", post_t)];
    let base = "relocate legacy => :: acme\nexisting acme::a()\nexisting acme::(anonymous union for au)\nexisting acme::(object of (anonymous union for au))\n";
    case("AU-declarable", &pre, &post, &["t.cpp"], &[], base);
    case("AU-declare-au-bu", &pre, &post, &["t.cpp"], &[], &format!("{base}existing acme::au\nexisting acme::bu\n"));
    case("AU-declare-au-bu-first", &pre, &post, &["t.cpp"], &[], &format!("existing acme::au\nexisting acme::bu\n{base}"));
    case("AU-declare-au-only", &pre, &post, &["t.cpp"], &[], &format!("{base}existing acme::au\n"));
    case("AU-control", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\n");

    // Variants: every class member must be refused.
    p5_scan(
        "MF1-anon-in-unnamed-struct",
        "namespace acme { struct { union { int sa; int sb; }; int sc; } sobj; int a() { return sobj.sa; } }\n",
        &[],
    );
    p5_scan(
        "MF1-anon-struct-in-anon-union",
        "namespace acme { static union { struct { int ua; int ub; }; int uc; }; int a() { return ua + uc; } }\n",
        &[],
    );
    p5_scan(
        "MF1-unnamed-namespace",
        "namespace acme { namespace { union { int nu; int nv; }; } int a() { return nu; } }\n",
        &[],
    );
    p5_scan(
        "MF1-class-field-anon-chain",
        "namespace acme { struct C { union { int cu; struct { int dd; }; }; int k; }; int a() { C c; return c.cu + c.dd; } }\n",
        &[],
    );
    p5_scan(
        "MF1-static-in-function",
        "namespace acme { int f() { static union { int lu; int lv; }; return lu; } }\n",
        &[],
    );
}

#[test]
fn zz_mf1_verify() {
    // End-to-end on the accepted variants: unnamed-namespace anonymous union.
    let src = "namespace acme { namespace { union { int nu; int nv; }; } int a() { return nu; } }\n";
    let pre_t = format!("{src}namespace legacy {{ int g() {{ return 1; }} }}\nint u() {{ return legacy::g() + acme::a(); }}\n");
    let post_t = format!("{src}namespace acme {{ int g() {{ return 1; }} }}\nint u() {{ return acme::g() + acme::a(); }}\n");
    let pre = [("t.cpp", pre_t.as_str())];
    let post = [("t.cpp", post_t.as_str())];
    case("UN-control", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\n");
    case("UN-whole-acme-blocked?", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme\n");
    // Anonymous struct inside a namespace-scope anonymous union.
    let src2 = "namespace acme { static union { struct { int ua; int ub; }; int uc; }; int a() { return ua + uc; } }\n";
    let pre2 = format!("{src2}namespace legacy {{ int g() {{ return 1; }} }}\nint u() {{ return legacy::g() + acme::a(); }}\n");
    let post2 = format!("{src2}namespace acme {{ int g() {{ return 1; }} }}\nint u() {{ return acme::g() + acme::a(); }}\n");
    let pre = [("t.cpp", pre2.as_str())];
    let post = [("t.cpp", post2.as_str())];
    case("AS-control", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\n");
}

fn both(tag: &str, pre: &[(&str, &str)], post: &[(&str, &str)], rules: &str, ex: &str, verify: bool) {
    let a = format!("{rules}{ex}");
    let b = format!("{ex}{rules}");
    if verify {
        case(&format!("{tag}-ruleFirst"), pre, post, &["t.cpp"], &[], &a);
        case(&format!("{tag}-existFirst"), pre, post, &["t.cpp"], &[], &b);
    } else {
        let r = recs_of(pre, post, &["t.cpp"], &[]);
        declare_only(&format!("{tag}-ruleFirst"), &r, &a);
        declare_only(&format!("{tag}-existFirst"), &r, &b);
    }
}

#[test]
fn zz_mf2() {
    // SA1 (inline namespace on the target chain): refused.
    let pre1 = "namespace acme { inline namespace v1 { int a() { return 0; } } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a(); }\n";
    let post1 = "namespace acme { inline namespace v1 { int a() { return 0; } namespace inner { int g() { return 1; } } } }\nint u() { return acme::inner::g() + acme::a(); }\n";
    let p = [("t.cpp", pre1)];
    let q = [("t.cpp", post1)];
    both("SA1-acme", &p, &q, "relocate legacy => acme::v1 :: inner\n", "existing acme\n", false);
    both("SA1-v1", &p, &q, "relocate legacy => acme::v1 :: inner\n", "existing acme::v1\n", false);
    // The rule names `acme :: inner` but the post puts inner inside the inline v1.
    both("SA1-elided-inline", &p, &q, "relocate legacy => acme :: inner\n", "existing acme::v1\n", true);
    both("SA1-elided-inline-noexisting", &p, &q, "relocate legacy => acme :: inner\n", "", true);
    both("SA1-correct-rule-no-existing", &p, &q, "relocate legacy => acme::v1 :: inner\n", "", true);

    // SA3 / nested target, post-only middle, C++17 nested namespace syntax in post.
    let pre3 = "namespace acme { int a() { return 0; } namespace side { int s() { return 5; } } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a() + acme::side::s(); }\n";
    let post3 = "namespace acme { int a() { return 0; } namespace side { int s() { return 5; } } }\nnamespace acme::inner::x { int g() { return 1; } }\nint u() { return acme::inner::x::g() + acme::a() + acme::side::s(); }\n";
    let p = [("t.cpp", pre3)];
    let q = [("t.cpp", post3)];
    both("SA3-acme", &p, &q, "relocate legacy => acme::inner :: x\n", "existing acme\n", false);
    both("SA3-side-sibling", &p, &q, "relocate legacy => acme::inner :: x\n", "existing acme::side\n", true);
    both("SA3-control", &p, &q, "relocate legacy => acme::inner :: x\n", "", true);
    // Pre has acme::inner too (pre and post): listing acme::inner, and acme::inner::x itself.
    let pre3b = "namespace acme { int a() { return 0; } namespace inner { int i() { return 6; } namespace x { int k() { return 7; } } } }\nnamespace legacy { int g() { return 1; } }\nint u() { return legacy::g() + acme::a() + acme::inner::i() + acme::inner::x::k(); }\n";
    let post3b = "namespace acme { int a() { return 0; } namespace inner { int i() { return 6; } namespace x { int k() { return 7; } } } }\nnamespace acme::inner::x { int g() { return 1; } }\nint u() { return acme::inner::x::g() + acme::a() + acme::inner::i() + acme::inner::x::k(); }\n";
    let p = [("t.cpp", pre3b)];
    let q = [("t.cpp", post3b)];
    both("SA3b-inner", &p, &q, "relocate legacy => acme::inner :: x\n", "existing acme::inner\n", false);
    both("SA3b-x-itself", &p, &q, "relocate legacy => acme::inner :: x\n", "existing acme::inner::x\n", false);
    // Target parent only in the pre-image.
    let pre3c = "namespace acme { int a() { return 0; } namespace gone { int z(); } }\nnamespace legacy { int g() { return 1; } }\n";
    let post3c = "namespace acme { int a() { return 0; } }\nnamespace acme2 { namespace x { int g() { return 1; } } }\n";
    let p = [("t.cpp", pre3c)];
    let q = [("t.cpp", post3c)];
    both("SA3c-pre-only-parent", &p, &q, "relocate legacy => acme::gone :: x\n", "existing acme\n", false);

    // SA4: two rules, only the second's target under the listed namespace.
    let pre4 = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace legacy { int g() { return 2; } }\nnamespace legacy2 { int h() { return 3; } }\nint u() { return acme::newlib::x() + legacy::g() + legacy2::h(); }\n";
    let post4 = "namespace acme { namespace newlib { int x() { return 1; } namespace sub { int h() { return 3; } } } int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::g() + acme::newlib::sub::h(); }\n";
    let p = [("t.cpp", pre4)];
    let q = [("t.cpp", post4)];
    both("SA4", &p, &q, "relocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\n", "existing acme::newlib\n", false);
    both("SA4-swapped-rules", &p, &q, "relocate legacy2 => acme::newlib :: sub\nrelocate legacy => :: acme\n", "existing acme::newlib\n", false);
    // Second rule an entity rule into the listed namespace.
    let post4e = "namespace acme { namespace newlib { int x() { return 1; } int h() { return 3; } } int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::g() + acme::newlib::h(); }\n";
    let q = [("t.cpp", post4e)];
    both("SA4-entity-rule", &p, &q, "relocate legacy => :: acme\nrelocate legacy2::h() => acme::newlib :: h\n", "existing acme::newlib\n", false);
    // Mid-file existing: rule / existing / rule.
    let r4 = recs_of(&p, &[("t.cpp", post4)], &["t.cpp"], &[]);
    declare_only("SA4-mid", &r4, "relocate legacy => :: acme\nexisting acme::newlib\nrelocate legacy2 => acme::newlib :: sub\n");

    // SA5: to_parent under the listed namespace: now accepted, must verify EQUAL.
    let pre5 = "namespace acme { namespace newlib { int x() { return 1; } namespace old { int h() { return 3; } } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::newlib::old::h() + legacy::g(); }\n";
    let post5 = "namespace acme { namespace newlib { int x() { return 1; } } int g() { return 2; } }\nnamespace moved { int h() { return 3; } }\nint u() { return acme::newlib::x() + moved::h() + acme::g(); }\n";
    let p = [("t.cpp", pre5)];
    let q = [("t.cpp", post5)];
    both("SA5", &p, &q, "relocate legacy => :: acme\nrelocate acme::newlib::old => :: moved\n", "existing acme::newlib\n", true);
    both("SA5-control", &p, &q, "relocate legacy => :: acme\nrelocate acme::newlib::old => :: moved\n", "", true);
    // SA5b.
    let pre5b = "namespace acme { int a() { return 0; } namespace old { int h() { return 3; } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::a() + acme::old::h() + legacy::g(); }\n";
    let post5b = "namespace acme { int a() { return 0; } }\nnamespace other { int g() { return 2; } }\nnamespace moved { int h() { return 3; } }\nint u() { return acme::a() + moved::h() + other::g(); }\n";
    let p = [("t.cpp", pre5b)];
    let q = [("t.cpp", post5b)];
    both("SA5b", &p, &q, "relocate legacy => :: other\nrelocate acme::old => :: moved\n", "existing acme\n", true);
    // SA5c: the moved-out entity is a function, not a namespace.
    let pre5c = "namespace acme { int a() { return 0; } int h() { return 3; } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::a() + acme::h() + legacy::g(); }\n";
    let post5c = "namespace acme { int a() { return 0; } }\nnamespace other { int g() { return 2; } int h() { return 3; } }\nint u() { return acme::a() + other::h() + other::g(); }\n";
    let p = [("t.cpp", pre5c)];
    let q = [("t.cpp", post5c)];
    both("SA5c-fn-out", &p, &q, "relocate legacy => :: other\nrelocate acme::h() => other :: h\n", "existing acme\n", true);
    // SA5d: moved out but the post keeps a same-named entity in the listed namespace (must not be EQUAL).
    let post5d = "namespace acme { int a() { return 0; } int h() { return 4; } }\nnamespace other { int g() { return 2; } int h() { return 3; } }\nint u() { return acme::a() + other::h() + other::g() + acme::h(); }\n";
    let q = [("t.cpp", post5d)];
    both("SA5d-out-and-new-same-name", &p, &q, "relocate legacy => :: other\nrelocate acme::h() => other :: h\n", "existing acme\n", true);

    // SA6 (N6): listed namespace below a rule's target receives moved members.
    let pre6 = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace legacy { namespace newlib { int g() { return 2; } } }\n";
    let post6 = "namespace acme { namespace newlib { int x() { return 1; } int g() { return 2; } } }\n";
    both("SA6", &[("t.cpp", pre6)], &[("t.cpp", post6)], "relocate legacy => :: acme\n", "existing acme::newlib\n", true);

    // SA7 / SA7b / SA7c (accepted).
    let pre7 = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::newlib::x() + legacy::g(); }\n";
    let post7 = "namespace acme { namespace newlib { int x() { return 1; } } int g() { return 2; } }\nint u() { return acme::newlib::x() + acme::g(); }\n";
    both("SA7", &[("t.cpp", pre7)], &[("t.cpp", post7)], "relocate legacy => :: acme\n", "existing acme::newlib\n", true);
    let post7b = "namespace acme { namespace newlib { int x() { return 1; } } namespace inner { int g() { return 2; } } }\nint u() { return acme::newlib::x() + acme::inner::g(); }\n";
    both("SA7b-sibling", &[("t.cpp", pre7)], &[("t.cpp", post7b)], "relocate legacy => acme :: inner\n", "existing acme::newlib\n", true);
    let pre7c = "namespace acme { inline namespace v1 { int x() { return 1; } } }\nnamespace legacy { int g() { return 2; } }\nint u() { return acme::x() + legacy::g(); }\n";
    let post7c = "namespace acme { inline namespace v1 { int x() { return 1; } } int g() { return 2; } }\nint u() { return acme::x() + acme::g(); }\n";
    both("SA7c-inline-listed", &[("t.cpp", pre7c)], &[("t.cpp", post7c)], "relocate legacy => :: acme\n", "existing acme::v1\n", true);
    // Sibling at the root.
    let post7d = "namespace acme { namespace newlib { int x() { return 1; } } }\nnamespace acme2 { int g() { return 2; } }\nint u() { return acme::newlib::x() + acme2::g(); }\n";
    both("SA7d-root-sibling", &[("t.cpp", pre7)], &[("t.cpp", post7d)], "relocate legacy => :: acme2\n", "existing acme\n", true);

    // SA8: rename inside the listed namespace.
    let pre8 = "namespace acme { namespace newlib { int x() { return 1; } int y() { return 4; } } }\nnamespace legacy { int g() { return 2; } }\n";
    let post8 = "namespace acme { namespace newlib { int x() { return 1; } int z() { return 4; } } int g() { return 2; } }\n";
    let p = [("t.cpp", pre8)];
    let q = [("t.cpp", post8)];
    both("SA8-newlib", &p, &q, "relocate legacy => :: acme\nrelocate acme::newlib::y() => acme::newlib :: z\n", "existing acme::newlib\n", false);
    both("SA8-acme", &p, &q, "relocate legacy => :: acme\nrelocate acme::newlib::y() => acme::newlib :: z\n", "existing acme\n", false);

    // Target is the listed namespace itself.
    both("SELF-root", &[("t.cpp", pre7)], &[("t.cpp", post7)], "relocate legacy => :: acme\n", "existing acme\n", false);
    let post9 = "namespace acme { namespace newlib { int x() { return 1; } int g() { return 2; } } }\nint u() { return acme::newlib::x() + acme::newlib::g(); }\n";
    both("SELF-nested", &[("t.cpp", pre7)], &[("t.cpp", post9)], "relocate legacy => acme :: newlib\n", "existing acme::newlib\n", false);
    both("SELF-nested-parent", &[("t.cpp", pre7)], &[("t.cpp", post9)], "relocate legacy => acme :: newlib\n", "existing acme\n", false);
    // Entity rule into the listed namespace.
    both("ENT-into", &[("t.cpp", pre7)], &[("t.cpp", post9)], "relocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\n", "existing acme::newlib\n", false);
}

#[test]
fn zz_mf1_verify2() {
    let src = "namespace acme { namespace { union { int nu; int nv; }; } int a() { return nu; } }\n";
    let pre_t = format!("{src}namespace legacy {{ int g() {{ return 1; }} }}\nint u() {{ return legacy::g() + acme::a(); }}\n");
    let post_t = format!("{src}namespace acme {{ int g() {{ return 1; }} }}\nint u() {{ return acme::g() + acme::a(); }}\n");
    let pre = [("t.cpp", pre_t.as_str())];
    let post = [("t.cpp", post_t.as_str())];
    case("UN-full", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::a()\nexisting acme::(anonymous namespace)::(anonymous union for nu)\nexisting acme::(anonymous namespace)::(object of (anonymous union for nu))\nexisting acme::(anonymous namespace)::nu\nexisting acme::(anonymous namespace)::nv\n");
    case("UN-no-fields", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::a()\nexisting acme::(anonymous namespace)::(anonymous union for nu)\nexisting acme::(anonymous namespace)::(object of (anonymous union for nu))\n");
    let src2 = "namespace acme { static union { struct { int ua; int ub; }; int uc; }; int a() { return ua + uc; } }\n";
    let pre2 = format!("{src2}namespace legacy {{ int g() {{ return 1; }} }}\nint u() {{ return legacy::g() + acme::a(); }}\n");
    let post2 = format!("{src2}namespace acme {{ int g() {{ return 1; }} }}\nint u() {{ return acme::g() + acme::a(); }}\n");
    let pre = [("t.cpp", pre2.as_str())];
    let post = [("t.cpp", post2.as_str())];
    case("AS-full", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::a()\nexisting acme::(anonymous union for ua)\nexisting acme::(object of (anonymous union for ua))\nexisting acme::ua\nexisting acme::ub\nexisting acme::uc\n");
    case("AS-no-ub", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::a()\nexisting acme::(anonymous union for ua)\nexisting acme::(object of (anonymous union for ua))\nexisting acme::ua\nexisting acme::uc\n");
    // The function-local anonymous union: is its ctor's parent a record?
    let src3 = "namespace acme { int f() { static union { int lu; int lv; }; return lu; } int h() { struct L { int lm() { return 1; } }; return L{}.lm(); } }\n";
    let pre3 = format!("{src3}namespace legacy {{ int g() {{ return 1; }} }}\nint u() {{ return legacy::g() + acme::f() + acme::h(); }}\n");
    let post3 = format!("{src3}namespace acme {{ int g() {{ return 1; }} }}\nint u() {{ return acme::g() + acme::f() + acme::h(); }}\n");
    let pre = [("t.cpp", pre3.as_str())];
    let post = [("t.cpp", post3.as_str())];
    case("FL-fh", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::f()\nexisting acme::h()\n");
    case("FL-fh-ctor", &pre, &post, &["t.cpp"], &[], "relocate legacy => :: acme\nexisting acme::f()\nexisting acme::h()\nexisting acme::f()::local(0)::(anonymous union)()\n");
}

#[test]
fn zz_sf1() {
    p5_scan(
        "SF1",
        "namespace acme {\n\
           enum class SE { P, Q };\n\
           enum UE { U1, U2 };\n\
           enum { AnonE1 };\n\
           using Al = int;\n\
           typedef int Td;\n\
           int v = 3;\n\
           extern \"C\" int cf();\n\
           extern \"C\" { int cg(); }\n\
           void vf(__builtin_va_list);\n\
           int f() { return 0; }\n\
           int h() { struct L { int lm() { return 1; } }; return L{}.lm(); }\n\
           auto lam = [] { return 1; };\n\
         }\n\
         int glob();\n\
         extern \"C\" int gcf();\n\
         namespace other { void wf(__builtin_va_list); }\n",
        &[],
    );
}
