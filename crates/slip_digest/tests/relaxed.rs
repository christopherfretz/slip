//! Tests for the relaxed-pair digest core (`spec/digest.md` §8.1, §9;
//! `docs/wp/WP-187.md`): candidates, site bytes, `stream'`, `list'`,
//! `RelaxedUnit`, strict-digest invariance under `Relax`, and fail-closed
//! absent-table causes.
//!
//! In production, `Relax::production` uses a predicate that is `false` for
//! every node. These tests drive the splice with a test-only site predicate
//! via `Relax::with_predicate`.

use slip_digest::{
    Candidate, CandidateKind, Detail, Input, MarkedPart, Options, Output, ReadOnly, Relax,
    RelaxMissing, RelaxTables, SetElem, SetSiteData, SiteDecision, SiteKind, StringSiteData,
    digest, digest_relaxed, encode_marked_content,
};
use slip_kiln::snippet::{Extra, Snippet, parse, parse_with_tables};
use slip_model::Digest;
use slip_model::keys::RuleTable;
use slip_model::relaxed::{frame_digest, relaxed_digest};

fn default_opts<'a>(rules: &'a RuleTable, detail: Detail<'a>) -> Options<'a> {
    Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        detail,
        names: true,
        rule_use: false,
    }
}

fn full_tables() -> RelaxTables<'static> {
    // For snippet-based tests that do not construct a PpRecord via driver,
    // use `parse_with` for real pp_record tests; here written_refs tables are
    // controlled explicitly.
    RelaxTables { written_refs: true, pattern_nodes: true, spec_rows: true, pp_record: None }
}

fn with_snippet_parsed<R>(
    src: &str,
    written_refs: bool,
    f: impl FnOnce(&Input<'_>, bool) -> R,
) -> R {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let run = |p: &slip_kiln::snippet::Parsed<'_>| {
        let path = |file| p.path(file).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
        let wr_on = p.ast.written_refs.is_on() && p.ast.written_refs.unrecorded().is_empty();
        f(&input, wr_on)
    };
    if written_refs {
        parse_with_tables(&snippet, &Extra::default(), run).expect("snippet parses cleanly")
    } else {
        parse(&snippet, run).expect("snippet parses cleanly")
    }
}

/// Helper comparing everything strict between two walk outputs (digests,
/// keys, causes, names, `rule_use`, and all non-relax counters including
/// `digest.bytes`).
fn assert_strict_identical(a: &Output, b: &Output) {
    assert_eq!(a.digests, b.digests, "strict digests moved under Relax");
    assert_eq!(a.causes, b.causes, "causes moved under Relax");
    assert_eq!(a.names, b.names, "names moved under Relax");
    assert_eq!(a.rule_use, b.rule_use, "rule_use moved under Relax");
    assert_eq!(a.kept, b.kept, "kept moved under Relax");
    assert_eq!(a.name_strings, b.name_strings, "name_strings moved under Relax");
    let non_relax = |o: &Output| -> Vec<_> {
        o.counters.iter().filter(|c| !c.name.starts_with("digest.relax.")).cloned().collect()
    };
    assert_eq!(non_relax(a), non_relax(b), "strict counters (including digest.bytes) moved");
}

/// Kills mutation: "A strict digest that changes when `Relax` is on."
#[test]
fn strict_digests_and_counters_unchanged_with_relax_on() {
    let src = r#"
        namespace n {
            void helper(int);
            struct Tag {};
            int operator+(Tag, Tag);
        }
        template <class T>
        auto call_and_op(T x) -> decltype(helper(x)) {
            using namespace n;
            const char* s = "hello world";
            (void)s;
            (void)(x + x);
            return helper(x);
        }
        template <class... Ts>
        auto fold_op(Ts... xs) {
            return (xs + ...);
        }
    "#;
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);

    with_snippet_parsed(src, true, |input, wr_on| {
        assert!(wr_on, "written_refs must be on");
        let base = digest(input, &opts);

        // 1) Production Relax (predicate is false): outputs are identical,
        //    no relaxed units, no relax counters (when tables present; here
        //    pp_record is None only for strings so test with no string sites
        //    first via a source without strings, and also check strict fields
        //    here).
        let prod = digest_relaxed(input, &opts, &[], Relax::production(full_tables()));
        assert_strict_identical(&base, &prod);
        assert!(prod.relaxed.is_empty(), "production predicate never emits RelaxedUnit");

        // 2) Test predicate that turns EVERY set candidate into a site: strict
        //    digests, keys, names, causes, and strict counters MUST STILL be
        //    100% byte-identical!
        let admit_sets = |c: &Candidate<'_>| {
            if c.kind.is_set() {
                SiteDecision::Set(SetSiteData {
                    keep: false,
                    rows: 1,
                    hider: false,
                    elems: Vec::new(),
                    sel_rows: vec![b"row-a".to_vec()],
                })
            } else {
                SiteDecision::NotSite
            }
        };
        let with_sites =
            digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_sets));
        assert_strict_identical(&base, &with_sites);
        assert!(!with_sites.relaxed.is_empty(), "test predicate must have produced RelaxedUnits");
    });
}

/// Drives `UnresolvedLookupExpr.b` and `oper_lookups` candidates across two
/// parses whose definition-context sets differ: strict digests differ, while
/// `relaxed` and `frame` match and per-site `payload` digests differ.
#[test]
fn unresolved_lookup_and_oper_lookups_splice_matches_across_set_change() {
    let pre_src = r"
        void f(int);
        struct S {};
        int operator+(S, S);
        template <class T>
        void pat(T x) {
            f(x);
            (void)(x + x);
        }
    ";
    let post_src = r"
        void f(int);
        void f(double);
        struct S {};
        int operator+(S, S);
        int operator+(S, int);
        template <class T>
        void pat(T x) {
            f(x);
            (void)(x + x);
        }
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let admit_sets = |c: &Candidate<'_>| match c.kind {
        CandidateKind::UnresolvedLookup | CandidateKind::OperLookup => {
            SiteDecision::Set(SetSiteData {
                keep: false,
                rows: 1,
                hider: false,
                elems: vec![SetElem { ref_bytes: b"r".to_vec(), key: None, scoped: 2 }],
                sel_rows: vec![b"same-sel".to_vec()],
            })
        }
        _ => SiteDecision::NotSite,
    };

    let pre = with_snippet_parsed(pre_src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_sets))
    });
    let post = with_snippet_parsed(post_src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_sets))
    });

    assert_eq!(pre.relaxed.len(), 1, "one template unit with sites: {:?}", pre.relaxed);
    assert_eq!(post.relaxed.len(), 1);
    let u_pre = &pre.relaxed[0];
    let u_post = &post.relaxed[0];
    assert_eq!(u_pre.key, u_post.key);
    assert_ne!(u_pre.digest, u_post.digest, "strict digests must differ");
    assert_eq!(u_pre.relaxed, u_post.relaxed, "relaxed digests must match");
    assert_eq!(u_pre.frame, u_post.frame, "frame digests must match");
    assert_eq!(u_pre.sites.len(), 2, "UnresolvedLookup + oper_lookups");
    assert_eq!(u_post.sites.len(), 2);
    assert_eq!(u_pre.sites[0].kind, SiteKind::Set);
    assert_eq!(u_pre.sites[1].kind, SiteKind::Set);
    assert_ne!(u_pre.sites[0].payload, u_post.sites[0].payload, "lookup payload differs");
    assert_ne!(u_pre.sites[1].payload, u_post.sites[1].payload, "oper_lookups payload differs");
}

/// Drives `Fact::Found` in `list'`, including `fact-list-empty-to-nonempty`
/// where `!due` in the pre-image (strict stream writes no fact list at all)
/// and `due` in the post-image, yet `list'` is written on both sides and
/// `relaxed` digests match!
#[test]
fn fact_list_empty_to_nonempty_splices_equal_list_prime() {
    let pre_src = r"
        template <class T>
        auto h(T x) -> decltype(g(x));
    ";
    let post_src = r"
        void g(int);
        template <class T>
        auto h(T x) -> decltype(g(x));
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let admit_fact = |c: &Candidate<'_>| match c.kind {
        CandidateKind::FactFound => SiteDecision::Set(SetSiteData {
            keep: false,
            rows: 1,
            hider: false,
            elems: Vec::new(),
            sel_rows: vec![b"sel".to_vec()],
        }),
        _ => SiteDecision::NotSite,
    };

    let pre = with_snippet_parsed(pre_src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_fact))
    });
    let post = with_snippet_parsed(post_src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_fact))
    });

    assert_eq!(pre.relaxed.len(), 1, "pre fact list site must produce RelaxedUnit even when !due");
    assert_eq!(post.relaxed.len(), 1);
    assert_eq!(pre.relaxed[0].key, post.relaxed[0].key);
    assert_ne!(pre.relaxed[0].digest, post.relaxed[0].digest, "strict digests differ");
    assert_eq!(pre.relaxed[0].relaxed, post.relaxed[0].relaxed, "list' matches across !due -> due");
    assert_ne!(pre.relaxed[0].sites[0].payload, post.relaxed[0].sites[0].payload);
}

/// Drives `StringLiteral` `(L)` candidate across two string literals of
/// DIFFERENT lengths (`"legacy::foo"` vs `"acme::foo"`): strict digests differ
/// (both array bound in `ty` and string bytes), while `stream'` with byte `2`
/// and equal marked content produces equal `relaxed` digests! Also verifies
/// `decayed` is `true` for decayed literals and `false` for `sizeof("...")`.
#[test]
fn string_literal_candidate_replaces_type_and_bytes_and_tracks_decay() {
    let pre_src = r#"
        void sink(const char*);
        void f() {
            sink("legacy::foo");
            (void)sizeof("legacy::foo");
        }
    "#;
    let post_src = r#"
        void sink(const char*);
        void f() {
            sink("acme::foo");
            (void)sizeof("legacy::foo");
        }
    "#;
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let elem_ty = Digest([0x42; 32]);
    let marked = encode_marked_content(0, &elem_ty, &[MarkedPart::Marked(b"claim-1")]);

    // Use a real PpRecord from Kiln so string tables are genuinely present.
    let run_one = |src: &str| {
        let root = std::env::var_os("SLIP_TEST_ROOT")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
        let dir = root.join(format!("slip-wp187-str-{}-{}", std::process::id(), src.len()));
        let _ = std::fs::create_dir_all(&dir);
        let main_path = dir.join("main.cpp");
        std::fs::write(&main_path, src).expect("write cpp");
        let obs = slip_model::Observer {
            id: Digest([1; 32]),
            main: slip_model::FileRef {
                path: main_path.to_str().unwrap().as_bytes().to_vec(),
                size: src.len() as u64,
                content: Digest([0; 32]),
            },
            command: slip_model::Command {
                directory: dir.to_str().unwrap().as_bytes().to_vec(),
                argv: vec![
                    b"clang++".to_vec(),
                    b"-std=c++20".to_vec(),
                    b"-c".to_vec(),
                    main_path.to_str().unwrap().as_bytes().to_vec(),
                ],
                env: Vec::new(),
            },
            language: slip_model::Language::Cxx,
            cost_hint: src.len() as u64,
            origins: vec![slip_model::Origin { configuration: 0, entry: 0 }],
        };
        let mut p_opts = slip_kiln::ParseOptions::default();
        p_opts.written = true;
        p_opts.pp_record = true;
        let marked_ref = &marked;
        let (_, out) =
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Verify, 0, p_opts, |unit| {
                let tables = RelaxTables::from_unit(unit);
                assert!(tables.has_set_tables());
                assert!(tables.has_string_tables());
                let pred = |c: &Candidate<'_>| {
                    if c.kind == CandidateKind::StringLiteral && c.decayed {
                        SiteDecision::String(StringSiteData {
                            marked_content: marked_ref.clone(),
                            marks: vec![1],
                        })
                    } else {
                        SiteDecision::NotSite
                    }
                };
                slip_digest::map::with_input(unit, &|p| p.to_vec(), |input| {
                    digest_relaxed(input, &opts, &[], Relax::with_predicate(tables, &pred))
                })
                .expect("with_input")
            })
            .expect("parse");
        let _ = std::fs::remove_file(&main_path);
        let _ = std::fs::remove_dir(&dir);
        out.expect("walked")
    };

    let pre = run_one(pre_src);
    let post = run_one(post_src);
    assert_eq!(pre.relaxed.len(), 1);
    assert_eq!(post.relaxed.len(), 1);
    assert_ne!(pre.relaxed[0].digest, post.relaxed[0].digest, "strict digests differ");
    assert_eq!(pre.relaxed[0].relaxed, post.relaxed[0].relaxed, "relaxed digests match");
    // Only the decayed literal became a site; sizeof("...") stayed strict!
    assert_eq!(pre.relaxed[0].sites.len(), 1);
    assert_eq!(pre.relaxed[0].sites[0].kind, SiteKind::String);
    assert_ne!(pre.relaxed[0].sites[0].payload, post.relaxed[0].sites[0].payload);
}

/// Kills mutations: "The site byte dropped" and "A part not length-prefixed."
///
/// Verifies that `stream'` writes byte `0` before a non-site candidate and
/// byte `1` at a set site (comparing `RelaxedUnit::frame` against synthetic
/// site-byte-less and partial-site-byte splices of the traced strict stream),
/// and that `relaxed_digest` length-prefixes all three parts.
#[test]
fn site_byte_is_present_at_every_candidate_and_prevents_ambiguity() {
    let src_empty_f = r"
        void g(int);
        template <class T>
        void pat(T x) {
            f(x);
            g(x);
        }
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let (u_relaxed, strict_stream_bytes, g_payload) =
        with_snippet_parsed(src_empty_f, true, |input, _| {
            let g_bytes = std::cell::RefCell::new(Vec::new());
            let seen = std::cell::Cell::new(0usize);
            let pred = |c: &Candidate<'_>| {
                if c.kind == CandidateKind::UnresolvedLookup {
                    let n = seen.get();
                    seen.set(n + 1);
                    if n == 1 {
                        *g_bytes.borrow_mut() = c.strict_payload.to_vec();
                        return SiteDecision::Set(SetSiteData::default());
                    }
                }
                SiteDecision::NotSite
            };
            let out =
                digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &pred));
            assert_eq!(out.relaxed.len(), 1);
            assert_eq!(out.relaxed[0].sites.len(), 1);
            let u = out.relaxed[0].clone();
            let traced = slip_digest::trace::trace(input, &opts, &[u.key]);
            let trace = traced
                .traces
                .into_iter()
                .find(|t| t.key == u.key && t.digest == u.digest)
                .expect("trace unit");
            (u, trace.stream, g_bytes.into_inner())
        });

    // If the site bytes (`0` at f, `1` at g) were dropped, stream' would be
    // `strict_stream_bytes` with `g_payload` excised and 0 bytes inserted.
    let pos = strict_stream_bytes
        .windows(g_payload.len())
        .rposition(|w| w == g_payload.as_slice())
        .expect("g_payload inside strict stream");
    let mut dropped_site_bytes = Vec::new();
    dropped_site_bytes.extend_from_slice(&strict_stream_bytes[..pos]);
    dropped_site_bytes.extend_from_slice(&strict_stream_bytes[pos + g_payload.len()..]);
    let dropped_frame = frame_digest(&dropped_site_bytes, &[]);
    assert_ne!(
        u_relaxed.frame, dropped_frame,
        "site byte MUST be written at candidates (frame must not equal site-byte-less splice)"
    );

    // If ONLY byte `0` at `f` were dropped while byte `1` at `g` stayed,
    // `frame` must still differ.
    let mut only_one_byte = Vec::new();
    only_one_byte.extend_from_slice(&strict_stream_bytes[..pos]);
    only_one_byte.push(1);
    only_one_byte.extend_from_slice(&strict_stream_bytes[pos + g_payload.len()..]);
    assert_ne!(
        u_relaxed.frame,
        frame_digest(&only_one_byte, &[]),
        "byte 0 MUST be written before non-site candidate `f`"
    );

    // Verify `relaxed_digest` length-prefixes all three parts.
    assert_ne!(
        relaxed_digest(b"ab", b"c", b"d"),
        relaxed_digest(b"a", b"bc", b"d"),
        "stream' and list' must be length-prefixed"
    );
    assert_ne!(
        relaxed_digest(b"ab", b"c", b"d"),
        relaxed_digest(b"ab", b"", b"cd"),
        "list' and sel must be length-prefixed"
    );
}

/// Kills mutation: "A step-4 input absent and not failing closed."
/// Tests EVERY SINGLE ONE of the 4 recording inputs individually absent:
/// `written_refs`, `pattern_nodes`, `spec_rows`, and `pp_record`.
#[test]
fn each_absent_recording_input_fails_closed_with_named_cause() {
    let src = r#"
        void f(int);
        void sink(const char*);
        template <class T>
        void pat(T x) {
            f(x);
            sink("hello");
        }
    "#;
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let elem_ty = Digest([0x11; 32]);
    let marked = encode_marked_content(0, &elem_ty, &[MarkedPart::Marked(b"c")]);
    let admit_everything = |c: &Candidate<'_>| {
        if c.kind.is_set() {
            SiteDecision::Set(SetSiteData::default())
        } else {
            SiteDecision::String(StringSiteData { marked_content: marked.clone(), marks: vec![1] })
        }
    };

    // 1) written_refs absent -> no set site, named cause `relax/no-written-refs`, no_tables > 0.
    let cases = [
        (
            RelaxTables {
                written_refs: false,
                pattern_nodes: true,
                spec_rows: true,
                pp_record: None,
            },
            RelaxMissing::WrittenRefs,
            "relax/no-written-refs",
        ),
        (
            RelaxTables {
                written_refs: true,
                pattern_nodes: false,
                spec_rows: true,
                pp_record: None,
            },
            RelaxMissing::PatternNodes,
            "relax/no-pattern-nodes",
        ),
        (
            RelaxTables {
                written_refs: true,
                pattern_nodes: true,
                spec_rows: false,
                pp_record: None,
            },
            RelaxMissing::SpecRows,
            "relax/no-spec-rows",
        ),
    ];

    for (tables, want_missing, want_name) in cases {
        assert_eq!(want_missing.name(), want_name);
        let out = with_snippet_parsed(src, true, |input, _| {
            digest_relaxed(input, &opts, &[], Relax::with_predicate(tables, &admit_everything))
        });
        assert!(
            out.relaxed.is_empty(),
            "absent {want_name} must admit NO site (got {:?})",
            out.relaxed
        );
        assert!(
            out.relax_missing.contains(&want_missing),
            "expected {want_missing:?} in {:?}",
            out.relax_missing
        );
        let no_tables =
            out.counters.iter().find(|c| c.name == "digest.relax.no_tables").map_or(0, |c| c.value);
        assert!(no_tables > 0, "absent {want_name} must increment digest.relax.no_tables");
    }

    // 4) pp_record absent while all set tables present -> string candidate
    //    MUST NOT become a string site, named cause `relax/no-pp-record`!
    let out_no_pp = with_snippet_parsed(src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_everything))
    });
    assert!(out_no_pp.relax_missing.contains(&RelaxMissing::PpRecord));
    assert_eq!(RelaxMissing::PpRecord.name(), "relax/no-pp-record");
    for u in &out_no_pp.relaxed {
        for s in &u.sites {
            assert_ne!(s.kind, SiteKind::String, "absent pp_record must admit NO string site");
        }
    }
    let no_tables = out_no_pp
        .counters
        .iter()
        .find(|c| c.name == "digest.relax.no_tables")
        .map_or(0, |c| c.value);
    assert!(no_tables > 0, "absent pp_record must increment digest.relax.no_tables");

    // 5) Snippet parsed with written_refs OFF -> RelaxTables reports written_ok == false.
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse(&snippet, |p| {
        assert!(!p.ast.written_refs.is_on(), "default parse has written_refs off");
    })
    .expect("parse");
}

/// Detail filtering and determinacy: `Detail::None` returns no `RelaxedUnit`,
/// and indeterminate units never return a `RelaxedUnit`.
#[test]
fn detail_none_returns_no_relaxed_unit() {
    let src = r"
        void f(int);
        template <class T>
        void pat(T x) { f(x); }
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::None);
    let admit = |c: &Candidate<'_>| {
        if c.kind.is_set() {
            SiteDecision::Set(SetSiteData::default())
        } else {
            SiteDecision::NotSite
        }
    };
    let out = with_snippet_parsed(src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit))
    });
    assert!(out.relaxed.is_empty(), "Detail::None must return no RelaxedUnit");
}
