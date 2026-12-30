//! WP-482. Survey discovery shares `decl_only_ties` (friends, block-scope
//! declarations, and keyless specialisations / deduction guides) with full
//! extraction, and runs under the reduced `decl_extents_only` parse options.
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::migrate::{FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, MembersFact, OwnershipFact};

use super::*;
use crate::case_scratch::Scratch;

fn check_census(header: &str, source: &str, needle: &str, entity_name: &str) {
    let scratch = Scratch::in_test_root_or_temp("wp482-discover-ties").unwrap();
    let tree =
        Tree::new(&scratch, "case", &[("h.h", header.as_bytes()), ("a.cpp", source.as_bytes())])
            .unwrap();
    let observer = tree.observer("a.cpp", "c++20", &[]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let own = Ownership {
        owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };

    // Full survey options (matching `survey_plan_parse_options`).
    let mut full_options = ParseOptions::default();
    full_options.pp_record = true;
    full_options.written = true;
    full_options.odr_uses = true;
    full_options.lookups = true;
    let (_, full_result) = tree
        .parse(&observer, &full_options, |unit| {
            assert_eq!(unit.errors(), 0);
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let full = extract_facts(unit, &rule, &own, &path).unwrap();
            let mut expected = BTreeMap::new();
            let mut target = None;
            let mut seen_names = Vec::new();
            for (blob, _) in full.blobs.values() {
                if let Some(row) = blob.row(FACT_KIND_MEMBERS) {
                    expected.insert(blob.file.clone(), MembersFact::from_bytes(row).unwrap());
                }
                if let Some(row) = blob.row(FACT_KIND_OWNERSHIP) {
                    let own = OwnershipFact::from_bytes(row).unwrap();
                    for ent in own.entities.iter().chain(own.local.iter()) {
                        seen_names.push(ent.name.clone());
                        if ent.name.split('(').next() == Some(entity_name) {
                            target = Some(ent.key);
                        }
                    }
                }
            }
            (expected, target, seen_names)
        })
        .unwrap();
    let (expected, target, seen_names) = full_result.expect("full parse");

    // Reduced survey-discover options (matching `survey_discover_parse_options`).
    let mut discover_options = ParseOptions::default();
    discover_options.pp_record = true;
    discover_options.decl_extents_only = true;
    let (_, discover_result) = tree
        .parse(&observer, &discover_options, |unit| {
            assert_eq!(unit.errors(), 0);
            assert!(!unit.ast().written_refs.is_on());
            assert!(!unit.ast().odr_uses.is_on());
            assert!(!unit.ast().lookup.journal.is_on());
            assert!(unit.ast().decl_extents.is_on());
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            discover_members(unit, &rule, &own, &path).unwrap()
        })
        .unwrap();
    let census = discover_result.expect("discover parse");

    assert_eq!(census, expected, "discovery census must match full extract under reduced options");
    let target = target.unwrap_or_else(|| {
        panic!("target entity {entity_name} not in ownership; saw {seen_names:?}")
    });
    let facts = &census[tree.root().join("h.h").as_os_str().as_encoded_bytes()];
    let [opening] = facts.openings.as_slice() else { panic!("{facts:?}") };
    let at = header.find(needle).unwrap() as u64;
    assert!(
        opening.members.iter().any(|m| m.key == target && (m.lo..m.hi).contains(&at)),
        "expected {entity_name} at span containing {at} in {:?}",
        opening.members
    );
}

fn check_friend(friend: &str, use_site: &str, name: &str) {
    let header = format!("namespace legacy {{ struct H {{ {friend} }}; }}\n");
    let source = format!("#include \"h.h\"\n{use_site}\n");
    check_census(&header, &source, friend, name);
}

#[test]
fn wp482_discover_places_inline_friend_operator() {
    check_friend(
        "friend bool operator==(const H&,const H&) {return true;}",
        "int f(legacy::H h){return h==h;}",
        "legacy::operator==",
    );
}

#[test]
fn wp482_discover_places_friend_class() {
    check_friend("friend class K;", "legacy::H h;", "legacy::K");
}

#[test]
fn wp482_discover_places_block_scope_entity() {
    let decl = "extern int bx;";
    let header = format!("namespace legacy {{ int f() {{ {decl} return bx; }} }}\n");
    let source = "#include \"h.h\"\nint caller() { return legacy::f(); }\n";
    check_census(&header, source, decl, "bx");
}

#[test]
fn wp482_discover_places_keyless_partial_specialisation() {
    let spec = "template <class T> requires ([] { return true; }()) struct C<T *> { int m() { return 3; } };";
    let header = format!(
        "namespace legacy {{\ntemplate <class T> struct C {{ int m() {{ return 1; }} }};\n{spec}\n}}\n"
    );
    let source = "#include \"h.h\"\nint use() { return legacy::C<int *>{}.m(); }\n";
    check_census(&header, source, spec, "legacy::C");
}

#[test]
fn wp482_discover_places_keyless_deduction_guide() {
    let guide = "template <class T> requires ([] { return true; }()) Box(T) -> Box<T>;";
    let header =
        format!("namespace legacy {{\ntemplate <class T> struct Box {{ T v; }};\n{guide}\n}}\n");
    let source = "#include \"h.h\"\nauto use() { return legacy::Box(1); }\n";
    check_census(&header, source, guide, "legacy::Box");
}

#[test]
fn wp501_written_snapshot_preserves_fact_bytes_and_only_lists_real_friends() {
    check_written_snapshot("wp501-written-friends", "");
}

#[test]
fn wp500_written_directive_and_friend_roundtrip_together() {
    check_written_snapshot("wp500-written-both", "using namespace legacy;\n");
}

fn check_written_snapshot(case: &str, directive: &str) {
    use slip_reduce::fold::Physical;

    const HEADER: &str = "namespace legacy { struct H { friend class K; }; int f() { extern int bx; return bx; } }\n";
    let source = format!(
        "#include \"h.h\"\n{directive}legacy::H h; int caller() {{ return legacy::f(); }}\n"
    );
    let scratch = Scratch::in_test_root_or_temp(case).unwrap();
    let tree =
        Tree::new(&scratch, "case", &[("h.h", HEADER.as_bytes()), ("a.cpp", source.as_bytes())])
            .unwrap();
    let observer = tree.observer("a.cpp", "c++20", &[]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let own = Ownership {
        owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    options.odr_uses = true;
    options.lookups = true;
    let (_, result) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
            let files = ReadOnlyFiles::new(Some(&own), unit.sm(), &path);
            let input = slip_digest::Input {
                ast: unit.ast(),
                sm: unit.sm(),
                subject_path: &path,
                inclusions: unit.inclusions(),
            };
            let digest = slip_digest::digest(&input, &digest_options(&rules, &files));
            let plain =
                extract_with_declarations(unit, &digest, &rule, &own, &path, None, false).unwrap();
            let mut written = Vec::new();
            let recorded = extract_with_declarations(
                unit,
                &digest,
                &rule,
                &own,
                &path,
                Some(&mut written),
                false,
            )
            .unwrap();
            // Compare the entire map, including each encoded blob and its content id.
            assert_eq!(recorded.blobs, plain.blobs);
            let (header, _) =
                plain.blobs.values().find(|(blob, _)| blob.file.ends_with(b"/h.h")).unwrap();
            let ownership =
                OwnershipFact::from_bytes(header.row(FACT_KIND_OWNERSHIP).unwrap()).unwrap();
            let key = |name: &str| {
                ownership
                    .entities
                    .iter()
                    .chain(&ownership.local)
                    .find(|e| e.name.split('(').next() == Some(name))
                    .unwrap_or_else(|| panic!("{name} absent from {ownership:?}"))
                    .key
            };
            let members = MembersFact::from_bytes(header.row(FACT_KIND_MEMBERS).unwrap()).unwrap();
            let [root] = members.openings.as_slice() else { panic!("{members:?}") };
            // Both declarations genuinely participate in placement, but
            // only K was written by a class, before block ties were added.
            for (name, text) in [("legacy::K", "friend class K;"), ("bx", "extern int bx;")] {
                let at = HEADER.find(text).unwrap() as u64;
                assert!(
                    root.members.iter().any(|m| m.key == key(name) && (m.lo..m.hi).contains(&at))
                );
            }
            let mut table = Physical::default();
            table.add_written(&written).unwrap();
            if directive.is_empty() {
                assert!(table.directives.is_empty());
            } else {
                let lo = source.find(directive).unwrap() as u64;
                let hi = lo + directive.trim_end().len() as u64;
                let names = &table.directives[&observer.main.path][&(lo, hi)];
                assert_eq!(names.len(), 1);
                let &(a, b, _, _) = names.first().unwrap();
                assert_eq!(&source[a as usize..b as usize], "legacy");
            }
            assert_eq!(
                table.friend_writers,
                BTreeMap::from([(key("legacy::K"), BTreeSet::from([key("legacy::H")]))])
            );
        })
        .unwrap();
    result.expect("full parse");
}

/// WP-800: what the planner takes for written in the text of another unit. An entity that
/// the unit declares at namespace scope too is not, so the write of the function does not
/// cover it when the write of that declaration is lost; the facts tie it all the same. The
/// ties are followed to the end: a class, a friend defined in it, a declaration in its body.
#[test]
fn the_planner_takes_only_what_is_declared_at_block_scope_alone() {
    let tied = |body: &str, unit: &str, standard: &str| -> [Vec<String>; 2] {
        let scratch = Scratch::in_test_root_or_temp("wp800-written-elsewhere").unwrap();
        let files = [("a.cpp", body.as_bytes())];
        let tree = Tree::new(&scratch, "case", &files).unwrap();
        let own = Ownership {
            owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
            readonly: vec![],
            rebuilt: vec![],
        };
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut options = ParseOptions::default();
        options.pp_record = true;
        let observer = tree.observer("a.cpp", standard, &[]);
        let (_, all) = tree
            .parse(&observer, &options, |parsed| {
                assert_eq!(parsed.errors(), 0);
                let path = |f| parsed.real_path(f).unwrap_or_default().to_vec();
                let (ast, sm) = (parsed.ast(), parsed.sm());
                let input = slip_digest::Input {
                    ast,
                    sm,
                    subject_path: &path,
                    inclusions: parsed.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let (mut ns, mut files) = (NsCache::new(&rule), FileCache::new(&own, &path));
                let mut names = BTreeMap::new();
                for d in ast.decls.ids() {
                    let e = keys.entity(d);
                    if ns.under_from(ast, e)
                        && let Some(k) = unit_key(ast, sm, &mut keys, &mut files, e)
                    {
                        // A block-scope declaration is displayed without its namespace.
                        let name = slip_digest::display_name(ast, e);
                        names.insert(k, name.replace("legacy::", ""));
                    }
                }
                let start = *names.iter().find(|(_, n)| *n == unit).expect(unit).0;
                let of = |ties: &FriendTies| {
                    let mut seen = BTreeSet::new();
                    ties.visit_tied(start, |k| seen.insert(k));
                    let mut found: Vec<_> = seen.iter().map(|k| names[k].clone()).collect();
                    found.sort();
                    found
                };
                let planner = written_elsewhere(parsed, &mut keys, &mut ns, &mut files).unwrap();
                let facts = decl_only_ties(parsed, &mut keys, &mut ns, &mut files, None).unwrap();
                [of(&planner), of(&facts)]
            })
            .unwrap();
        all.expect("a parse")
    };
    for standard in ["c++17", "c++20", "c++23"] {
        let alone = "namespace legacy { inline int f() { int g(); return 1; } }\n";
        assert_eq!(tied(alone, "f()", standard), [["g()"]; 2], "{standard}");
        for both in [
            format!("namespace legacy {{ int g(); }}\n{alone}"),
            format!("{alone}namespace legacy {{ int g(); }}\n"),
        ] {
            let [planner, facts] = tied(&both, "f()", standard);
            assert!(planner.is_empty(), "{standard}: {planner:?}");
            assert_eq!(facts, ["g()"], "{standard}");
        }
        let friend = "namespace legacy {\n\
                      struct S { friend int h(S) { extern int v; int g(); return 1; } };\n}\n";
        let all = ["g()", "h(S)", "v"];
        assert_eq!(tied(friend, "S", standard), [all; 2], "{standard}");
    }
}

/// What `take` reads from the ties of the friend lines of `a.cpp`, for every line and for
/// the hard ones only (WP-827). It also gets the name of each unit. `readonly` names the
/// directories that are not owned.
fn of_friend_ties<T: Send>(
    texts: &[(&str, &str)],
    readonly: &[&str],
    take: impl Fn(&FriendTies, &BTreeMap<Digest, String>) -> T + Sync,
) -> [T; 2] {
    let scratch = Scratch::in_test_root_or_temp("wp827-friend-ties").unwrap();
    let files: Vec<_> = texts.iter().map(|&(path, text)| (path, text.as_bytes())).collect();
    let tree = Tree::new(&scratch, "case", &files).unwrap();
    let bytes = |path: &std::path::Path| path.as_os_str().as_encoded_bytes().to_vec();
    let own = Ownership {
        owned: vec![bytes(tree.root())],
        readonly: readonly.iter().map(|dir| bytes(&tree.root().join(dir))).collect(),
        rebuilt: vec![],
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let mut options = ParseOptions::default();
    options.pp_record = true;
    let (_, found) = tree
        .parse(&tree.observer("a.cpp", "c++20", &[]), &options, |parsed| {
            assert_eq!(parsed.errors(), 0, "{texts:?}");
            let path = |f| parsed.real_path(f).unwrap_or_default().to_vec();
            let (ast, sm) = (parsed.ast(), parsed.sm());
            let input = slip_digest::Input {
                ast,
                sm,
                subject_path: &path,
                inclusions: parsed.inclusions(),
            };
            let mut keys = Keys::new(&input);
            let (mut ns, mut files) = (NsCache::new(&rule), FileCache::new(&own, &path));
            let mut names = BTreeMap::new();
            for d in ast.decls.ids() {
                let e = keys.entity(d);
                if let Some(k) = unit_key(ast, sm, &mut keys, &mut files, e) {
                    names.insert(k, slip_digest::display_name(ast, e).replace("legacy::", ""));
                }
            }
            [FriendLines::Every, FriendLines::HardOnly].map(|lines| {
                let ties = friend_ties_of(parsed, &mut keys, &mut ns, &mut files, lines).unwrap();
                take(&ties, &names)
            })
        })
        .unwrap();
    found.expect("a parse")
}

/// The ties of each form of a friend line in `legacy::C`, as `friend`-`class` pairs, with
/// the links themselves.
fn friend_links(body: &str) -> [Vec<(String, BTreeSet<Digest>)>; 2] {
    of_friend_ties(&[("a.cpp", body)], &[], |ties, names| {
        let link = |(f, c, _): &(Digest, Digest, Vec<u8>)| {
            (format!("{}-{}", names[f], names[c]), BTreeSet::from([*f, *c]))
        };
        ties.links.iter().map(link).collect()
    })
}

/// The classes that soft friend lines declare, as `friend`-`class` pairs.
fn soft_tags(texts: &[(&str, &str)], readonly: &[&str]) -> [Vec<String>; 2] {
    of_friend_ties(texts, readonly, |ties, names| {
        ties.soft_tags.iter().map(|(_, f, c)| format!("{}-{}", names[f], names[c])).collect()
    })
}

/// WP-827: which friend lines are soft, and that the fold refuses a plan that parts the
/// two ends of a line that is not.
#[test]
fn wp827_only_a_function_that_the_class_declares_is_a_hard_friend() {
    let class = |before: &str, line: &str| {
        format!("namespace legacy {{ {before} class C {{ {line} int n; }}; }}\n")
    };
    let hard = [
        ("", "friend int f(C &c) { return c.n; }", "f(C &)-C"),
        ("", "friend int f(C &);", "f(C &)-C"),
        ("", "template <class T> friend int f(C &, T);", "f-C"),
        // The type of the function comes from an alias.
        ("using F = int(int);", "friend F f;", "f(int)-C"),
    ];
    for (before, line, tie) in hard {
        let [every, only] = friend_links(&class(before, line));
        assert_eq!(every, only, "{line}");
        let [(name, ends)] = &only[..] else { panic!("{line}: {only:?}") };
        assert_eq!(name, tie, "{line}");
        let ends: Vec<_> = ends.iter().copied().collect();
        let ties = BTreeMap::from([(ends[0], BTreeSet::from([ends[1]]))]);
        for held in &ends {
            let error = slip_reduce::fold::check_ties(&ties, &|k| k == held).unwrap_err();
            assert!(error.to_string().contains("friend_first_declaration"), "{line}: {error}");
        }
        slip_reduce::fold::check_ties(&ties, &|_| true).unwrap();
        slip_reduce::fold::check_ties(&ties, &|_| false).unwrap();
    }
    let soft = [
        ("", "friend class W;", "W-C"),
        ("class W;", "friend class W;", "W-C"),
        ("class W;", "friend W;", "W-C"),
        ("", "template <class T> friend class W;", "W-C"),
        ("template <class T> class W;", "template <class T> friend class W;", "W-C"),
        // Without a specialisation of its own, `W<int>` is the unit of the template.
        ("template <class T> struct W {};", "friend struct W<int>;", "W-C"),
        (
            "template <class T> struct W {}; template <> struct W<int> {};",
            "friend struct W<int>;",
            "W<int>-C",
        ),
        ("class C; int f(C &);", "friend int f(C &);", "f(C &)-C"),
    ];
    for (before, line, tie) in soft {
        let [every, only] = friend_links(&class(before, line));
        assert!(every.iter().any(|(name, _)| name == tie), "{before} {line}: {every:?}");
        assert!(only.is_empty(), "{before} {line}: {only:?}");
    }
}

/// WP-827 (`spec/landed/migrate/WP-827.md`, "A class that only friend lines declare"): a
/// soft line whose friend is declared before it declares no class. The friend has an
/// opening of its own, or a declaration in a file that is not owned.
#[test]
fn wp827_a_line_that_only_finds_its_friend_declares_no_class() {
    let tags =
        |body: &str| soft_tags(&[("a.cpp", &format!("namespace legacy {{ {body} }}\n"))], &[]);
    assert_eq!(tags("class A { friend class W; };"), [vec![], vec!["W-A".to_owned()]]);
    for body in [
        "class W; class A { friend class W; };",
        "class W; class A { friend W; };",
        "template <class T> class W; class A { template <class T> friend class W; };",
        "class A; int f(const A &); class A { friend int f(const A &); };",
    ] {
        assert_eq!(tags(body), [Vec::<String>::new(), vec![]], "{body}");
    }
}

/// WP-827: not only the first line that names a class template declares it. No declaration
/// at namespace scope comes before the second line either.
#[test]
fn wp827_each_line_that_names_a_class_template_declares_it() {
    let text = "namespace legacy { class A { template <class T> friend class W; };\n\
                class B { template <class T> friend class W; }; }\n";
    let [off, mut on] = soft_tags(&[("a.cpp", text)], &[]);
    on.sort_unstable();
    assert_eq!([off, on], [vec![], vec!["W-A".to_owned(), "W-B".to_owned()]]);
}

/// WP-827: a line in a file that is not owned declares no class for the run. No edit
/// writes that file, so nothing there moves.
#[test]
fn wp827_a_line_in_a_file_that_is_not_owned_declares_no_class() {
    let texts = [
        ("a.cpp", "#include \"dep/d.h\"\n"),
        ("dep/d.h", "namespace legacy { class A { friend class W; }; }\n"),
    ];
    assert_eq!(soft_tags(&texts, &[]), [vec![], vec!["W-A".to_owned()]]);
    assert_eq!(soft_tags(&texts, &["dep"]), [Vec::<String>::new(), vec![]]);
}
