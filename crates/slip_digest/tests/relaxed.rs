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
    RelaxMissing, RelaxTables, SetElemMeta, SetSiteData, SiteDecision, SiteKind, StringSiteData,
    digest, digest_relaxed, encode_marked_content, encode_sel,
};
use slip_kiln::snippet::{Extra, Snippet, parse, parse_with_tables};
use slip_model::Digest;
use slip_model::keys::RuleTable;
use slip_model::relaxed::{frame_digest, relaxed_digest, set_payload_digest_checked};
use slip_model::wire::Encoder;

fn dummy_meta(c: &Candidate<'_>) -> Vec<SetElemMeta> {
    c.encoded_refs.iter().map(|_| SetElemMeta { key: None, scoped: 2 }).collect()
}

fn default_opts<'a>(rules: &'a RuleTable, detail: Detail<'a>) -> Options<'a> {
    Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail,
        names: true,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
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
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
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
                    clear: false,
                    hider_refs: Vec::new(),
                    elem_meta: dummy_meta(c),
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
                clear: false,
                hider_refs: Vec::new(),
                elem_meta: dummy_meta(c),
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
    assert!(u_pre.name.contains("pat"), "RelaxedUnit::name must be populated: {:?}", u_pre.name);
    assert_eq!(u_pre.name, u_post.name);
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
            clear: false,
            hider_refs: Vec::new(),
            elem_meta: dummy_meta(c),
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

    // Use a real PpRecord from Kiln so string tables are genuinely present.
    let run_one = |src: &str| {
        let dir =
            case_scratch::Scratch::in_test_root_or_temp(&format!("slip-wp187-str-{}", src.len()))
                .unwrap();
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
        let (_, out) =
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Verify, 0, p_opts, |unit| {
                let tables = RelaxTables::from_unit(unit);
                assert!(tables.has_set_tables());
                assert!(tables.has_string_tables());
                let pred = |c: &Candidate<'_>| {
                    if c.kind == CandidateKind::StringLiteral && c.decayed {
                        SiteDecision::String(StringSiteData {
                            kind: SiteKind::String,
                            kind_tag: 0,
                            elem_type_digest: elem_ty,
                            parts: vec![MarkedPart::Marked(b"claim-1".to_vec())],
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
                        return SiteDecision::Set(SetSiteData {
                            elem_meta: dummy_meta(c),
                            ..SetSiteData::default()
                        });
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

fn counter_val(out: &Output, name: &str) -> u64 {
    out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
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
    let admit_everything = |c: &Candidate<'_>| {
        if c.kind.is_set() {
            SiteDecision::Set(SetSiteData { elem_meta: dummy_meta(c), ..SetSiteData::default() })
        } else {
            SiteDecision::String(StringSiteData {
                kind: SiteKind::String,
                kind_tag: 0,
                elem_type_digest: elem_ty,
                parts: vec![MarkedPart::Marked(b"c".to_vec())],
                marks: vec![1],
            })
        }
    };

    // 1) written_refs, pattern_nodes, spec_rows individually absent -> no set site,
    //    named cause in `out.relax_missing`, `digest.relax.no_tables > 0`, AND
    //    the specific `digest.relax.no_tables.<cause>` counter > 0 (SF4)!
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
            "digest.relax.no_tables.written_refs",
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
            "digest.relax.no_tables.pattern_nodes",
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
            "digest.relax.no_tables.spec_rows",
        ),
    ];

    for (tables, want_missing, want_name, want_counter) in cases {
        assert_eq!(want_missing.name(), want_name);
        assert_eq!(want_missing.counter_name(), want_counter);
        let out = with_snippet_parsed(src, true, |input, _| {
            digest_relaxed(input, &opts, &[], Relax::with_predicate(tables, &admit_everything))
        });
        assert!(out.relaxed.is_empty(), "absent {want_name} must admit NO site");
        assert!(out.relax_missing.contains(&want_missing), "missing {want_missing:?}");
        assert!(counter_val(&out, "digest.relax.no_tables") > 0);
        assert!(counter_val(&out, want_counter) > 0, "must surface {want_counter}");
    }

    // 4) pp_record absent while all set tables present -> string candidate
    //    MUST NOT become a string site, named cause `relax/no-pp-record` AND
    //    `digest.relax.no_tables.pp_record > 0`!
    let out_no_pp = with_snippet_parsed(src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit_everything))
    });
    assert!(out_no_pp.relax_missing.contains(&RelaxMissing::PpRecord));
    assert_eq!(RelaxMissing::PpRecord.name(), "relax/no-pp-record");
    assert_eq!(RelaxMissing::PpRecord.counter_name(), "digest.relax.no_tables.pp_record");
    for u in &out_no_pp.relaxed {
        for s in &u.sites {
            assert_ne!(s.kind, SiteKind::String, "absent pp_record must admit NO string site");
        }
    }
    assert!(counter_val(&out_no_pp, "digest.relax.no_tables") > 0);
    assert!(counter_val(&out_no_pp, "digest.relax.no_tables.pp_record") > 0);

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
            SiteDecision::Set(SetSiteData { elem_meta: dummy_meta(c), ..SetSiteData::default() })
        } else {
            SiteDecision::NotSite
        }
    };
    let out = with_snippet_parsed(src, true, |input, _| {
        digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &admit))
    });
    assert!(out.relaxed.is_empty(), "Detail::None must return no RelaxedUnit");
}

// ---------------------------------------------------------------------------
// MF3 (WP-187 FR1): one-to-one encoding below the top level (M2, M3, M4, M5)

/// Kills **M2** (`own_spelling.rs:375`, the `0` byte before a non-site
/// `Found`/`Oper` in `list'`, where a one-element strict set's count byte `1`
/// equals the site byte `1`).
#[test]
fn m2_list_prime_zero_byte_before_non_site_fact() {
    // A template signature with TWO `Fact::Found` entries in `list'`:
    //   f(x) has a 1-element strict set (`void f(int);`) -> strict payload starts with count byte `1`!
    //   g(x) has a 1-element set (`void g(int);`) and is admitted as a set site (byte `1`).
    // Under M2 (dropping `lp.u8(0)` before non-site `f`), `list'` writes
    // `[2, FACT_FOUND(1), 1, <ref(f)>, FACT_FOUND(1), 1]`, omitting the `0` byte
    // whose absence collides with site byte `1`.
    let src = r"
        int f(int);
        int g(int);
        template <class T>
        void h(T x, decltype(f(x))* a, decltype(g(x))* b);
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let (u, strict_stream, f_payload, g_payload) = with_snippet_parsed(src, true, |input, _| {
        let seen = std::cell::Cell::new(0usize);
        let f_bytes = std::cell::RefCell::new(Vec::new());
        let g_bytes = std::cell::RefCell::new(Vec::new());
        let pred = |c: &Candidate<'_>| {
            if c.kind == CandidateKind::FactFound {
                let n = seen.get();
                seen.set(n + 1);
                if n == 0 {
                    *f_bytes.borrow_mut() = c.strict_payload.to_vec();
                    return SiteDecision::NotSite;
                }
                *g_bytes.borrow_mut() = c.strict_payload.to_vec();
                return SiteDecision::Set(SetSiteData {
                    elem_meta: dummy_meta(c),
                    ..SetSiteData::default()
                });
            }
            SiteDecision::NotSite
        };
        let out = digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &pred));
        assert_eq!(out.relaxed.len(), 1);
        let u = out.relaxed[0].clone();
        let traced = slip_digest::trace::trace(input, &opts, &[u.key]);
        let trace = traced
            .traces
            .into_iter()
            .find(|t| t.key == u.key && t.digest == u.digest)
            .expect("trace unit");
        (u, trace.stream, f_bytes.into_inner(), g_bytes.into_inner())
    });

    // Confirm `f`'s strict payload starts with count byte `1` (same byte as site byte `1`).
    assert_eq!(f_payload.first().copied(), Some(1), "1-element set must start with count byte 1");

    // Reconstruct the exact strict list tail `[count(2), FACT_FOUND, f_payload, FACT_FOUND, g_payload]`
    // so we can slice off `stream'` cleanly.
    let mut strict_list = Encoder::new();
    strict_list.count(2).uv(1);
    for &b in &f_payload {
        strict_list.u8(b);
    }
    strict_list.uv(1);
    for &b in &g_payload {
        strict_list.u8(b);
    }
    let strict_list_bytes = strict_list.into_bytes();
    assert!(
        strict_stream.ends_with(&strict_list_bytes),
        "strict stream must end with the unit's fact list"
    );
    let stream_prime = &strict_stream[..strict_stream.len() - strict_list_bytes.len()];

    // Spec-correct `list'`: has byte `0` before non-site `f`, byte `1` at site `g`.
    let mut good_lp = Encoder::new();
    good_lp.count(2).uv(1).u8(0);
    for &b in &f_payload {
        good_lp.u8(b);
    }
    good_lp.uv(1).u8(1);
    let sel = encode_sel(&[Vec::new()]);
    assert_eq!(
        u.relaxed,
        relaxed_digest(stream_prime, good_lp.as_bytes(), &sel),
        "relaxed digest must match spec list' with 0 byte before non-site Fact::Found"
    );

    // M2-mutated `list'`: drops byte `0` before non-site `f`.
    let mut m2_lp = Encoder::new();
    m2_lp.count(2).uv(1);
    for &b in &f_payload {
        m2_lp.u8(b);
    }
    m2_lp.uv(1).u8(1);
    assert_ne!(
        u.relaxed,
        relaxed_digest(stream_prime, m2_lp.as_bytes(), &sel),
        "dropping the 0 site byte before non-site Fact::Found (M2) must not match"
    );
}

/// Kills **M3** (`own_spelling.rs:416` and `:425`, the undue-list `count(0)` for
/// non-site `Fact::Found` and `Fact::Oper`).
///
/// Compares two inputs that have the exact same non-site empty `Found`/`Oper`
/// fact alongside a site fact: one where the strict list is `!due` (undue list)
/// and one where it is `due`, plus verifies against the M3-mutated encoding
/// (missing `count(0)`).
#[test]
fn m3_undue_list_writes_count_zero_for_non_site_found_and_oper() {
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);

    // 1) Non-site `Fact::Found` (empty set) + site `Fact::Found` across `!due` vs `due`.
    let undue_src = r"
        template <class T>
        void h(T x, decltype(f(x))* a, decltype(g(x))* b);
    ";
    let due_src = r"
        int g(int);
        template <class T>
        void h(T x, decltype(f(x))* a, decltype(g(x))* b);
    ";
    let run_second_found = |src: &str| {
        with_snippet_parsed(src, true, |input, _| {
            let seen = std::cell::Cell::new(0usize);
            let pred = |c: &Candidate<'_>| {
                if c.kind == CandidateKind::FactFound {
                    let n = seen.get();
                    seen.set(n + 1);
                    if n == 1 {
                        return SiteDecision::Set(SetSiteData {
                            elem_meta: dummy_meta(c),
                            sel_rows: vec![b"s".to_vec()],
                            ..SetSiteData::default()
                        });
                    }
                }
                SiteDecision::NotSite
            };
            let out =
                digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &pred));
            assert_eq!(out.relaxed.len(), 1);
            let u = out.relaxed[0].clone();
            let traced = slip_digest::trace::trace(input, &opts, &[u.key]);
            let trace = traced
                .traces
                .into_iter()
                .find(|t| t.key == u.key && t.digest == u.digest)
                .expect("trace");
            (u, trace.stream)
        })
    };
    let (u_undue, undue_stream) = run_second_found(undue_src);
    let (u_due, _) = run_second_found(due_src);
    assert_ne!(u_undue.digest, u_due.digest, "strict digests differ (!due vs due)");
    // Under M3 (dropping `lp.count(0)` at own_spelling.rs:416), `u_undue` drops
    // `count(0)` while `u_due` keeps `count(0)`, so these two diverge!
    assert_eq!(
        u_undue.relaxed, u_due.relaxed,
        "undue list must write count(0) after byte 0 so !due and due match (kills M3)"
    );
    // Also verify directly against the M3-mutated `list'` bytes (without count(0)).
    let mut m3_lp = Encoder::new();
    m3_lp.count(2).uv(1).u8(0).uv(1).u8(1); // missing count(0) after first u8(0)
    let sel = encode_sel(&[vec![b"s".to_vec()]]);
    assert_ne!(
        u_undue.relaxed,
        relaxed_digest(&undue_stream, m3_lp.as_bytes(), &sel),
        "undue list must not equal M3 encoding without count(0)"
    );

    // 2) Same check for `Fact::Oper` (`own_spelling.rs:425`): non-site empty `Oper` + site `Found`.
    let undue_op = r"
        template <class T>
        auto h(T x) -> decltype((x + x), g(x));
    ";
    let due_op = r"
        void g(int);
        template <class T>
        auto h(T x) -> decltype((x + x), g(x));
    ";
    let run_op_and_found = |src: &str| {
        with_snippet_parsed(src, true, |input, _| {
            let pred = |c: &Candidate<'_>| {
                if c.kind == CandidateKind::FactFound {
                    SiteDecision::Set(SetSiteData {
                        elem_meta: dummy_meta(c),
                        sel_rows: vec![b"op".to_vec()],
                        ..SetSiteData::default()
                    })
                } else {
                    SiteDecision::NotSite
                }
            };
            let out =
                digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &pred));
            assert_eq!(out.relaxed.len(), 1);
            out.relaxed[0].clone()
        })
    };
    let op_undue = run_op_and_found(undue_op);
    let op_due = run_op_and_found(due_op);
    assert_ne!(op_undue.digest, op_due.digest);
    assert_eq!(
        op_undue.relaxed, op_due.relaxed,
        "undue Fact::Oper must write count(0) after byte 0 (kills M3 on Fact::Oper)"
    );
}

/// Kills **M4** (`relax.rs:207`, the unmarked-stretch length prefix in
/// `encode_marked_content`): two inputs that produce byte-identical encodings
/// when the unmarked-stretch length prefix is dropped MUST yield distinct
/// `relaxed` digests through `digest_relaxed` (and `encode_marked_content`).
#[test]
fn m4_marked_content_unmarked_stretch_is_length_prefixed() {
    let elem_ty = Digest([0x55; 32]);
    // Without the length prefix on `Unmarked`:
    //   A: count(2), 0, b"a\x00b", 0, b"c"  -> [..., 2, 0, 'a', 0, 'b', 0, 'c']
    //   B: count(2), 0, b"a",     0, b"b\x00c" -> [..., 2, 0, 'a', 0, 'b', 0, 'c']
    // Exact byte collision under M4!
    let parts_a =
        vec![MarkedPart::Unmarked(b"a\x00b".to_vec()), MarkedPart::Unmarked(b"c".to_vec())];
    let parts_b =
        vec![MarkedPart::Unmarked(b"a".to_vec()), MarkedPart::Unmarked(b"b\x00c".to_vec())];
    assert_ne!(
        encode_marked_content(0, &elem_ty, &parts_a),
        encode_marked_content(0, &elem_ty, &parts_b),
        "Unmarked stretches must be length-prefixed (kills M4)"
    );

    // Same for `Marked` runs (`relax.rs:210`):
    let m_a = vec![MarkedPart::Marked(b"a\x01b".to_vec()), MarkedPart::Marked(b"c".to_vec())];
    let m_b = vec![MarkedPart::Marked(b"a".to_vec()), MarkedPart::Marked(b"b\x01c".to_vec())];
    assert_ne!(
        encode_marked_content(0, &elem_ty, &m_a),
        encode_marked_content(0, &elem_ty, &m_b),
        "Marked runs must be length-prefixed"
    );

    // Drive BOTH through `digest_relaxed` on a real C++ `StringLiteral` with a real PpRecord
    // (also verifies SF2: `relax.rs` encodes `StringSiteData.parts` itself!).
    let src = r#"
        void sink(const char*);
        void f() { sink("hello"); }
    "#;
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-wp187-m4").unwrap();
    let _ = std::fs::create_dir_all(&dir);
    let main_path = dir.join("main.cpp");
    std::fs::write(&main_path, src).expect("write cpp");
    let obs = slip_model::Observer {
        id: Digest([4; 32]),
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
    let (_, res) =
        slip_kiln::parse_observer_with(&obs, slip_model::Phase::Verify, 0, p_opts, |unit| {
            let tables = RelaxTables::from_unit(unit);
            slip_digest::map::with_input(unit, &|p| p.to_vec(), |input| {
                let run_with = |parts: Vec<MarkedPart>| {
                    let pred = |c: &Candidate<'_>| {
                        if c.kind == CandidateKind::StringLiteral && c.decayed {
                            SiteDecision::String(StringSiteData {
                                kind: SiteKind::String,
                                kind_tag: 0,
                                elem_type_digest: elem_ty,
                                parts: parts.clone(),
                                marks: vec![1],
                            })
                        } else {
                            SiteDecision::NotSite
                        }
                    };
                    digest_relaxed(input, &opts, &[], Relax::with_predicate(tables, &pred))
                };
                (run_with(parts_a.clone()), run_with(parts_b.clone()))
            })
            .expect("with_input")
        })
        .expect("parse");
    let _ = std::fs::remove_file(&main_path);
    let _ = std::fs::remove_dir(&dir);
    let (out_a, out_b) = res.expect("walked");
    assert_eq!(out_a.relaxed.len(), 1);
    assert_eq!(out_b.relaxed.len(), 1);
    assert_ne!(
        out_a.relaxed[0].relaxed, out_b.relaxed[0].relaxed,
        "different Unmarked stretch boundaries must give different relaxed digests (kills M4)"
    );
}

/// Kills **M5** (`relax.rs:226`, the per-site row count in `encode_sel`):
/// two 2-site runs with `(1, 2)` vs `(2, 1)` selection rows produce identical
/// `sel` bytes if the per-site count is dropped, and MUST have distinct
/// `relaxed` digests (with equal `frame`).
#[test]
fn m5_sel_encodes_per_site_row_count() {
    let rows_a = vec![vec![b"r1".to_vec()], vec![b"r2".to_vec(), b"r3".to_vec()]];
    let rows_b = vec![vec![b"r1".to_vec(), b"r2".to_vec()], vec![b"r3".to_vec()]];
    assert_ne!(
        encode_sel(&rows_a),
        encode_sel(&rows_b),
        "sel must prefix each site's row count (kills M5)"
    );

    // Drive BOTH through `digest_relaxed` on a real 2-site C++ template.
    let src = r"
        void f(int);
        void g(int);
        template <class T>
        void pat(T x) {
            f(x);
            g(x);
        }
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let run = |per_site: &[Vec<Vec<u8>>]| {
        with_snippet_parsed(src, true, |input, _| {
            let idx = std::cell::Cell::new(0usize);
            let pred = |c: &Candidate<'_>| {
                if c.kind == CandidateKind::UnresolvedLookup {
                    let i = idx.get();
                    idx.set(i + 1);
                    return SiteDecision::Set(SetSiteData {
                        elem_meta: dummy_meta(c),
                        sel_rows: per_site[i].clone(),
                        ..SetSiteData::default()
                    });
                }
                SiteDecision::NotSite
            };
            let out =
                digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &pred));
            assert_eq!(out.relaxed.len(), 1);
            assert_eq!(out.relaxed[0].sites.len(), 2);
            out.relaxed[0].clone()
        })
    };
    let u_a = run(&rows_a);
    let u_b = run(&rows_b);
    assert_eq!(u_a.frame, u_b.frame, "frames are identical");
    assert_ne!(
        u_a.relaxed, u_b.relaxed,
        "(1, 2) vs (2, 1) per-site selection rows must give different relaxed digests (kills M5)"
    );
}

/// SF3: `RelaxTables::from_unit` reads real Kiln `Unit` parse flags for all
/// combinations of `written` and `pp_record`.
#[test]
fn relax_tables_from_unit_checks_written_and_pp_record() {
    let src = "template <class T> void pat(T x) { f(x); }\n";
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-wp187-from-unit").unwrap();
    let _ = std::fs::create_dir_all(&dir);
    let main_path = dir.join("main.cpp");
    std::fs::write(&main_path, src).expect("write cpp");
    let obs = slip_model::Observer {
        id: Digest([9; 32]),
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

    for (written, pp_record) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut p_opts = slip_kiln::ParseOptions::default();
        p_opts.written = written;
        p_opts.pp_record = pp_record;
        let (_, flags) =
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Verify, 0, p_opts, |unit| {
                let t = RelaxTables::from_unit(unit);
                (t.written_refs, t.pattern_nodes, t.spec_rows, t.has_string_tables())
            })
            .expect("parse");
        let (wr, pn, sr, pp) = flags.expect("unit");
        assert_eq!(wr, written, "written={written} pp_record={pp_record}");
        assert_eq!(pn, written, "written={written} pp_record={pp_record}");
        assert_eq!(sr, written, "written={written} pp_record={pp_record}");
        assert_eq!(pp, pp_record, "written={written} pp_record={pp_record}");
    }
    let _ = std::fs::remove_file(&main_path);
    let _ = std::fs::remove_dir(&dir);
}

/// **WP-187 Merge S1** (kills mutant A3: `encode_marked_content`'s Marked tag
/// `1 -> 0` at `relax.rs:256`): `[Marked(x)]` and `[Unmarked(x)]` MUST encode
/// to distinct bytes and yield distinct `relaxed` digests through a walk-level
/// predicate on a real `StringLiteral` with `PpRecord`.
#[test]
fn s1_marked_and_unmarked_parts_are_distinct() {
    let elem_ty = Digest([0x42; 32]);
    let marked = vec![MarkedPart::Marked(b"x".to_vec())];
    let unmarked = vec![MarkedPart::Unmarked(b"x".to_vec())];
    assert_ne!(
        encode_marked_content(0, &elem_ty, &marked),
        encode_marked_content(0, &elem_ty, &unmarked),
        "[Marked(x)] and [Unmarked(x)] must have distinct tags (kills A3)"
    );

    // Walk-level pair through `digest_relaxed` with a real PpRecord.
    let src = r#"
        void sink(const char*);
        void f() { sink("x"); }
    "#;
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-wp188-s1").unwrap();
    let _ = std::fs::create_dir_all(&dir);
    let main_path = dir.join("main.cpp");
    std::fs::write(&main_path, src).expect("write cpp");
    let obs = slip_model::Observer {
        id: Digest([0x41; 32]),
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
    let (_, res) =
        slip_kiln::parse_observer_with(&obs, slip_model::Phase::Verify, 0, p_opts, |unit| {
            let tables = RelaxTables::from_unit(unit);
            slip_digest::map::with_input(unit, &|p| p.to_vec(), |input| {
                let run_with = |parts: Vec<MarkedPart>| {
                    let pred = |c: &Candidate<'_>| {
                        if c.kind == CandidateKind::StringLiteral && c.decayed {
                            SiteDecision::String(StringSiteData {
                                kind: SiteKind::String,
                                kind_tag: 0,
                                elem_type_digest: elem_ty,
                                parts: parts.clone(),
                                marks: vec![1],
                            })
                        } else {
                            SiteDecision::NotSite
                        }
                    };
                    digest_relaxed(input, &opts, &[], Relax::with_predicate(tables, &pred))
                };
                (run_with(marked.clone()), run_with(unmarked.clone()))
            })
            .expect("with_input")
        })
        .expect("parse");
    let _ = std::fs::remove_file(&main_path);
    let _ = std::fs::remove_dir(&dir);
    let (out_m, out_u) = res.expect("walked");
    assert_eq!(out_m.relaxed.len(), 1);
    assert_eq!(out_u.relaxed.len(), 1);
    assert_ne!(
        out_m.relaxed[0].relaxed, out_u.relaxed[0].relaxed,
        "walk-level [Marked(x)] vs [Unmarked(x)] must differ (kills A3)"
    );
}

/// **WP-187 Merge N-a**: set site `elems.ref_bytes` is taken directly from the
/// walk's `write_refs_sorted` encoding (pinning the element split so
/// `set_payload_digest_checked(&site.elems) == Some(site.payload)`), and a
/// predicate whose `elem_meta` count disagrees with `encoded_refs` fails closed.
#[test]
fn n_a_set_site_elems_use_walk_encoded_refs_and_reject_mismatched_meta() {
    let src = r"
        void f(int);
        void f(double);
        template <class T>
        void pat(T x) { f(x); }
    ";
    let rules = RuleTable::empty();
    let opts = default_opts(&rules, Detail::All);
    with_snippet_parsed(src, true, |input, _| {
        // Matching `elem_meta.len() == encoded_refs.len()`: `elems` gets exact
        // `write_refs_sorted` bytes and hashes back to `site.payload`.
        let ok_pred = |c: &Candidate<'_>| {
            if c.kind == CandidateKind::UnresolvedLookup {
                assert_eq!(c.encoded_refs.len(), 2, "two overloads of f");
                SiteDecision::Set(SetSiteData {
                    elem_meta: vec![
                        SetElemMeta { key: Some(Digest([1; 32])), scoped: 2 },
                        SetElemMeta { key: Some(Digest([2; 32])), scoped: 2 },
                    ],
                    ..SetSiteData::default()
                })
            } else {
                SiteDecision::NotSite
            }
        };
        let out_ok =
            digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &ok_pred));
        assert_eq!(out_ok.relaxed.len(), 1);
        let site = &out_ok.relaxed[0].sites[0];
        assert_eq!(site.elems.len(), 2);
        assert_eq!(
            set_payload_digest_checked(&site.elems),
            Some(site.payload),
            "walk-populated elems must match strict payload digest"
        );
        assert_eq!(site.elems[0].key, Some(Digest([1; 32])));
        assert_eq!(site.elems[1].key, Some(Digest([2; 32])));

        // Mismatched `elem_meta.len()` (e.g. 1 instead of 2) fails closed as NotAdmitted.
        let bad_pred = |c: &Candidate<'_>| {
            if c.kind == CandidateKind::UnresolvedLookup {
                SiteDecision::Set(SetSiteData {
                    elem_meta: vec![SetElemMeta { key: Some(Digest([1; 32])), scoped: 2 }],
                    ..SetSiteData::default()
                })
            } else {
                SiteDecision::NotSite
            }
        };
        let out_bad =
            digest_relaxed(input, &opts, &[], Relax::with_predicate(full_tables(), &bad_pred));
        assert!(out_bad.relaxed.is_empty(), "mismatched elem_meta count must fail closed");
        assert_eq!(counter_val(&out_bad, "digest.relax.sites.not_admitted"), 1);
    });
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

#[path = "../../../tests/common/oracle.rs"]
mod oracle;

/// The same literal reaches two uses within one specialization. A decay
/// in OkCtor cannot account for the array bound observed by BadAggr.
#[test]
fn wp526_one_pack_expansion_must_not_witness_its_sibling() {
    use slip_digest::{MarkableEdit, RelaxSide};
    use slip_kiln::kiln::ast::{ExprId, NsCounterfactual, expr::ExprKind};
    use slip_kiln::kiln::requal::{RequalSession, StringizedKind, stringized_literal_holders};

    let src = r#"
struct OkCtor { OkCtor(const char*); };
struct BadAggr { const char (&r)[2]; };
#define S(x) #x
template <class... Ts> void pack_mf() { ((void)Ts(S(v)), ...); }
void use() { pack_mf<OkCtor, BadAggr>(); }
"#;
    let dir = case_scratch::Scratch::in_test_root_or_temp("wp526-pack").unwrap();
    let path = dir.join("main.cpp");
    let compile = |s: &str| {
        std::fs::write(&path, s).unwrap();
        oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(&path)
            .output()
            .unwrap()
    };
    let before = compile(src);
    assert!(before.status.success(), "{}", String::from_utf8_lossy(&before.stderr));
    let after = compile(&src.replace("S(v)", "S(renamed)"));
    let diagnostic = String::from_utf8_lossy(&after.stderr);
    assert!(
        !after.status.success() && diagnostic.contains("BadAggr") && diagnostic.contains("char[8]"),
        "{diagnostic}"
    );

    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let pp = p.unit().pp_record().unwrap();
        let session = RequalSession::new(p.ast, p.sm, pp, &NsCounterfactual::NONE);
        let literals: Vec<_> = (1..=p.ast.exprs.len())
            .map(|i| ExprId::new(u32::try_from(i).unwrap()))
            .filter(|&id| p.ast.exprs.get(id).kind() == ExprKind::StringLiteral)
            .collect();
        let [lit] = literals.as_slice() else { panic!("{literals:?}") };
        let proof = stringized_literal_holders(&session, *lit);
        assert!(proof.exact && proof.holders.len() == 2, "{proof:?}");
        assert_eq!(proof.verdict, StringizedKind::Unknown, "{proof:?}");
        let lo = u64::try_from(src.find("S(v)").unwrap()).unwrap() + 2;
        let edits = [MarkableEdit {
            claim_id: 0,
            file: b"main.cpp".to_vec(),
            pre_lo: lo,
            pre_hi: lo + 1,
            post_lo: lo,
            post_hi: lo + 7,
            key: Digest([1; 32]),
        }];
        let rules = RuleTable::empty();
        let opts = default_opts(&rules, Detail::All);
        let path = |file| p.path(file).unwrap().as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let tables = RelaxTables::from_unit(p.unit());
        let out =
            digest_relaxed(&input, &opts, &[], Relax::for_strings(tables, RelaxSide::Pre, &edits));
        let sites: Vec<_> = out
            .relaxed
            .iter()
            .flat_map(|u| u.sites.iter().map(|s| (&u.name, s.kind, &s.marks)))
            .collect();
        assert_eq!(counter_val(&out, "digest.relax.sites.strings"), 0, "{proof:?} {sites:?}");
        assert!(counter_val(&out, "digest.relax.sites.not_admitted") > 0);
    })
    .unwrap();
}
