//! `cargo xtask corpus scorecard` (`spec/harness.md` §6.7) over a corpus of
//! one file, with a stand-in `slip`: the history lines of whole runs. The
//! numbers read from a store of the real `slip` are the conformance cases'
//! (`crates/slip_cli/tests/transform_conformance.rs`).

#![cfg(target_os = "linux")]

mod common;

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use common::Fixture;
use slip_exec::store::{Access, Object, Store};
use slip_model::edits::{Claim, Edits, Piece, Reason, Stance};
use slip_model::editset::{Edit, EditSet, SetInsertions, SetState};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::result::{self, RunVerdict, State, Tally, TransformResult};
use slip_model::transform::{Ownership, Script, TransformKind};
use slip_model::{Counter, Digest, FileRef, Outcome, Phase, Shard, Status, Transform};
use xtask::corpus::migrate::{Env, Failure};
use xtask::corpus::scorecard::{self, Options};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn shard(edits: Edits) -> Shard {
    Shard {
        observer: d(9),
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(edits.files.clone()),
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: Some(edits),
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
    }
}

/// A repository with the registry `rows`, a configured corpus of one file
/// and one test binary, and the tools a run starts. The test `S.a` passes
/// unless `breaks` is there and the source says `int b`.
struct World {
    f: Fixture,
    repo: PathBuf,
    env: Env,
}

const ROWS: &str = "[right]\nwhy = \"w\"\ntransform = \"t.cpp\"\nargs = ['-DNAME=\"right\"']\n\
    target = \"mini\"\n\
    [refused]\nwhy = \"w\"\ntransform = \"t.cpp\"\nargs = ['-DNAME=\"refused\"']\n\
    target = \"mini\"\n\
    [declared]\nwhy = \"w\"\ntransform = \"t.cpp\"\nargs = ['-DNAME=\"right\"']\n\
    target = \"mini\"\nexpected_diff = [\"T1:S.a\"]\n";

impl World {
    fn new(name: &str) -> World {
        let f = Fixture::empty(name);
        f.write(
            "ws/kiln/scripts/oss/projects.toml",
            "[mini]\nurl = \"https://example.org/mini.git\"\ntag = \"v1.0\"\n",
        );
        f.write(
            "ws/bench/corpora.toml",
            "[mini]\nkiln = \"mini\"\ncxx_std = 20\nbuild_type = \"Release\"\n\
             c_compiler = \"sh\"\ncxx_compiler = \"sh\"\nconfigure = []\ngenerate = [\"gen\"]\n",
        );
        f.write(
            "ws/bench/targets.toml",
            "[mini]\ncorpus = \"mini\"\nfrom = \"a\"\nto = \"b\"\nowned = [\"src\"]\n\
             tests = [\"T1\"]\ntier = \"manual\"\nstate = \"planned\"\n",
        );
        f.write("ws/bench/scorecard.toml", ROWS);
        f.write("ws/t.cpp", "// transform\n");
        let corpus = f.path("corpus/mini");
        let (src, build) = (corpus.join("src"), corpus.join("build"));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&build).unwrap();
        let unit = src.join("a.cpp");
        fs::write(&unit, "int a = 1;\n").unwrap();
        let db = format!(
            "[{{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"c++\",\"-c\",\"{}\"]}}]\n",
            build.display(),
            unit.display(),
            unit.display(),
        );
        fs::write(build.join("compile_commands.json"), db).unwrap();
        fs::write(corpus.join("fetch.stamp"), "step fetch\ncommit c1\n").unwrap();
        fs::write(corpus.join("configure.stamp"), "step configure\n").unwrap();

        let reply = f.path("reply");
        fs::create_dir_all(&reply).unwrap();
        for (file, text) in [
            ("index-1.json", r#"{"reply":{"codemodel-v2":{"jsonFile":"cm.json"}}}"#),
            (
                "cm.json",
                r#"{"configurations":[{"targets":[{"id":"t1#","name":"T1","jsonFile":"t1.json"}]}]}"#,
            ),
            (
                "t1.json",
                r#"{"id":"t1#","name":"T1","dependencies":[],"artifacts":[{"path":"bin/T1"}],"sources":[{"path":"a.cpp","compileGroupIndex":0}]}"#,
            ),
        ] {
            fs::write(reply.join(file), text).unwrap();
        }
        let tools = f.path("tools");
        fs::create_dir_all(&tools).unwrap();
        common::make_script(
            &tools.join("cmake"),
            &format!(
                "set -eu\nmkdir -p .cmake/api/v1/reply\ncp {}/* .cmake/api/v1/reply/\n\
                 printf '[]\\n' > compile_commands.json\n",
                reply.display()
            ),
        );
        // `make` runs in the build directory beside the sources.
        for (name, failures) in [("passes", ""), ("fails", r#","failures":[{"failure":"x"}]"#)] {
            let report = format!(
                r#"{{"testsuites":[{{"name":"S","testsuite":[{{"name":"a","status":"RUN","result":"COMPLETED"{failures}}}]}}]}}"#
            );
            common::make_script(
                &f.path(name),
                &format!(
                    "for a; do case \"$a\" in --gtest_output=json:*) out=${{a#--gtest_output=json:}} \
                     ;; esac; done\nprintf '%s\\n' '{report}' > \"$out\"\n"
                ),
            );
        }
        let world = f.path("breaks").parent().unwrap().display().to_string();
        common::make_script(
            &tools.join("make"),
            &format!(
                "set -eu\nmkdir -p bin\nw={world}\nif [ -e $w/breaks ] && grep -q 'int b' \
                 ../src/a.cpp; then t=fails; else t=passes; fi\nrm -f bin/T1\ncp $w/$t bin/T1\n"
            ),
        );
        // GNU time's report, for the figures the command reads.
        common::make_script(
            &tools.join("time"),
            "[ \"$1 $2\" = '-v -o' ] || exit 98\nout=$3\nshift 3\n\"$@\"\ns=$?\n\
             printf '\\tUser time (seconds): 1.50\\n\\tSystem time (seconds): 0.25\\n\\tMaximum \
             resident set size (kbytes): 2048\\n' > \"$out\"\nexit $s\n",
        );
        let mut path = OsString::from(&tools);
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let env = Env {
            corpus_dir: Some(f.path("corpus").into_os_string()),
            target_dir: Some(f.path("target").into_os_string()),
            path: Some(path),
            probe_cache: None,
        };
        let repo = f.path("ws").canonicalize().unwrap();
        World { f, repo, env }
    }

    /// The store of a `check` that ends in `state`; its ids.
    #[allow(clippy::too_many_lines, reason = "every member of the records, once")]
    fn records(&self, name: &str, state: State) -> (Digest, Digest) {
        let st = Store::open(&self.f.path(name), Access::Exclusive).unwrap();
        let request = Transform {
            kind: TransformKind::Script,
            ownership: Ownership {
                owned: vec![b"/s".to_vec()],
                readonly: Vec::new(),
                rebuilt: Vec::new(),
            },
            indivisible: false,
            rename: None,
            script: Some(Script {
                id: d(5),
                file: b"t.cpp".to_vec(),
                options: Vec::new(),
                steps: 1,
                bytes: 1,
                depth: 1,
            }),
        };
        let transform = st.publish_object(Object::Transform, &request.to_bytes()).unwrap();
        let counter = |name: &str, value| Counter { name: name.to_owned(), value };
        let (pre, post) = ("int a = 1;\n", "int b = 1;\n");
        let files = vec![FileRef {
            path: b"/s/a.cpp".to_vec(),
            size: pre.len() as u64,
            content: content_digest(pre.as_bytes()),
        }];
        let pieces = vec![Piece::Literal(b"b".to_vec())];
        let shard = shard(Edits {
            scheme: 1,
            transform,
            failure: None,
            files: files.clone(),
            subjects: Vec::new(),
            links: Vec::new(),
            claims: vec![Claim {
                file: 0,
                lo: 4,
                hi: 5,
                stance: Stance::Replace,
                pieces: pieces.clone(),
                subjects: Vec::new(),
                reason: Reason::None,
                tiers: 1,
                macro_site: None,
                votes: 1,
                notes: Vec::new(),
            }],
            groups: Vec::new(),
            reports: Vec::new(),
            changed: Vec::new(),
            renamed: Vec::new(),
            instances: Vec::new(),
            insertions: Vec::new(),
            insert_groups: Vec::new(),
        });
        st.publish_shard(&d(1), Phase::Map, 1, &d(9), &shard.to_bytes()).unwrap();
        let set = EditSet {
            scheme: 1,
            plan: d(1),
            round: 1,
            transform,
            basis: d(3),
            state: SetState::Accepted,
            files,
            subjects: Vec::new(),
            rules: Vec::new(),
            edits: vec![Edit {
                file: 0,
                lo: 4,
                hi: 5,
                pieces,
                subjects: Vec::new(),
                tiers: 1,
                macro_site: None,
                notes: Vec::new(),
                observers: 1,
                votes: 1,
                first: vec![d(9)],
            }],
            groups: Vec::new(),
            changed: Vec::new(),
            kept: Vec::new(),
            unresolved: Vec::new(),
            refusals: Vec::new(),
            reports: Vec::new(),
            failures: Vec::new(),
            unparsed: Vec::new(),
            counters: vec![counter("reduce.groups", 1), counter("reduce.groups.rejected", 0)],
            instances: Vec::new(),
            unresolved_reasons: Vec::new(),
            insertions: SetInsertions::default(),
            pins: Vec::new(),
            residue: Vec::new(),
            flat: None,
        };
        let edits = st.publish_object(Object::EditSet, &set.to_bytes()).unwrap();
        let content =
            |s: &str| Content { size: s.len() as u64, content: content_digest(s.as_bytes()) };
        let overlay = Overlay {
            edits,
            files: vec![OverlayFile {
                path: b"/s/a.cpp".to_vec(),
                pre: content(pre),
                post: content(post),
                spans: Vec::new(),
            }],
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let overlay = st.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
        let accepted = state == State::Verified;
        let r = TransformResult {
            scheme: 1,
            plan: d(1),
            round: 1,
            transform,
            edits,
            declared: Some(d(0x44)),
            overlay: Some(overlay),
            state,
            partial: false,
            allow_unparsed: false,
            verdict: Some(if accepted { RunVerdict::Verified } else { RunVerdict::NotVerified }),
            tally: Tally {
                selected: 1,
                verified: u64::from(accepted),
                mismatch: u64::from(!accepted),
                ..Tally::default()
            },
            agreement: Vec::new(),
            unused: Vec::new(),
            spellings: result::Spellings { obligations: 0, passed: 0, failed: Vec::new() },
            residue: Vec::new(),
            exempt: Vec::new(),
            tokens: result::Tokens::default(),
            unwitnessed_patterns: Vec::new(),
            run_reasons: Vec::new(),
            limits: Vec::new(),
        };
        (edits, st.publish_object(Object::Result, &r.to_bytes()).unwrap())
    }

    /// The stand-in `slip`. It records its commands; `check` writes the
    /// candidate for the sources it is asked about: `int a` to `int b`, or
    /// back (to `int c` when `back.wrong` is there). The transform's
    /// argument `NAME="refused"` ends in `not_verified`.
    fn slip(&self) -> PathBuf {
        let slip = self.f.path("bin/slip");
        let (e1, r1) = self.records("verified", State::Verified);
        let (e2, r2) = self.records("not_verified", State::NotVerified);
        assert_eq!(e1, e2);
        let w = self.f.path("verified").parent().unwrap().display().to_string();
        common::make_script(
            &slip,
            &format!(
                "w={w}\ncmd=$1\nshift\necho \"$cmd $*\" >> $w/log\nstore= patch= src= state=\n\
                 while [ $# -gt 0 ]; do\n  case \"$1\" in\n    --store) store=$2 ;;\n    \
                 --candidate-patch) patch=$2 ;;\n    --relative-to) src=$2 ;;\n    \
                 --transform-arg) state=$2 ;;\n  esac\n  shift\ndone\ncase \"$cmd\" in\n\
                 plan) mkdir -p $store; echo \"plan {plan}\" ;;\n\
                 map) case \"$state\" in *refused*) s=not_verified ;; *) s=verified ;; esac\n  \
                 cp -r $w/$s/. $store/; echo $s > $store/says; echo \"round 1\" ;;\n\
                 reduce) echo \"edits {e1}\"; echo \"state accepted\" ;;\n\
                 check) s=$(cat $store/says); echo \"state accepted\"\n  \
                 if [ $s = verified ]; then r={r1}; a=accepted; else r={r2}; a='NOT accepted'; fi\n  \
                 echo \"result $r\"; echo \"state $s\"\n  \
                 old=$(cat $src/a.cpp)\n  new='int b = 1;'\n  \
                 if [ \"$old\" = \"$new\" ]; then new='int a = 1;'; [ -e $w/back.wrong ] && \
                 new='int c = 1;'; fi\n  \
                 printf -- '--- a.cpp\\n+++ a.cpp\\n@@ -1 +1 @@\\n-%s\\n+%s\\n' \"$old\" \"$new\" \
                 > $patch\n  echo \"candidate patch $patch: $a (state $s)\" ;;\n*) exit 99 ;;\nesac\n\
                 exit 0\n",
                plan = d(1),
            ),
        );
        slip
    }

    /// Runs the scorecard; whether it passed, what it printed, the history.
    fn run(&self, o: Options) -> (bool, String, Vec<Value>) {
        let o =
            Options { slip: Some(self.f.path("bin/slip")), work: Some(self.f.path("work")), ..o };
        let mut out = Vec::new();
        let passed = scorecard::run(&self.repo, &o, &self.env, &mut out)
            .unwrap_or_else(|e| panic!("{e:?}\n{}", String::from_utf8_lossy(&out)));
        let history = fs::read_to_string(self.repo.join(scorecard::HISTORY)).unwrap();
        let lines = history.lines().map(|l| json::parse(l.as_bytes()).unwrap()).collect();
        (passed, String::from_utf8(out).unwrap(), lines)
    }
}

fn at<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("no {path}: {v:?}")))
}

fn text(v: &Value, path: &str) -> String {
    json::write_compact(at(v, path)).unwrap()
}

fn rows(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

/// `spec/harness.md` §6.7.3: an accepted candidate whose test fails is
/// `wrong` and one that is not accepted and passes is a false refusal;
/// neither is the other, the declared test is no failure, and each run adds
/// a line.
#[test]
fn wp592_wrong_and_false_refusals_are_counted_and_every_run_is_a_line() {
    let w = World::new("scorecard-judged");
    w.slip();
    let build = |names: &[&str]| Options { rows: rows(names), build: true, ..Options::default() };

    let (passed, out, lines) = w.run(build(&["right", "refused"]));
    assert!(!passed, "a row that is not accepted fails the command: {out}");
    assert_eq!(lines.len(), 2, "{out}");
    let (right, refused) = (&lines[0], &lines[1]);
    for (line, state, wrong, refusals, left) in [
        (right, "\"verified\"", "0", "0", "{}"),
        (refused, "\"not_verified\"", "0", "1", "{\"mismatch\":1}"),
    ] {
        assert_eq!(text(line, "state"), state);
        assert_eq!(text(line, "wrong"), wrong);
        assert_eq!(text(line, "false_refusals"), refusals);
        assert_eq!(text(line, "units.left"), left);
        assert_eq!(text(line, "tests"), "\"passed\"");
        assert_eq!(text(line, "units.proposed"), "1");
        assert_eq!(text(line, "owned_bytes"), "11");
        assert_eq!(text(line, "stages.map.cpu_s"), "1.75");
        assert_eq!(text(line, "peak_rss.coordinator"), "2097152");
    }
    assert_eq!(text(right, "passed"), "true");
    assert_eq!(text(refused, "passed"), "false");

    // `slip check` prints the edit set's state before its own: the document
    // holds the verdict.
    let document = |row: &str| {
        let bytes = fs::read(w.f.path("work").join(row).join("script.json")).unwrap();
        json::parse(&bytes).unwrap()
    };
    assert_eq!(text(&document("right"), "state"), "\"verified\"");
    assert_eq!(text(&document("refused"), "state"), "\"not_verified\"");

    fs::write(w.f.path("breaks"), "").unwrap();
    let (passed, out, lines) = w.run(build(&["right"]));
    assert!(!passed, "{out}");
    assert_eq!(lines.len(), 3, "a run adds to the history: {out}");
    assert_eq!(text(&lines[2], "wrong"), "1");
    assert_eq!(text(&lines[2], "tests"), "\"failed\"");
    assert_eq!(text(&lines[2], "false_refusals"), "0");

    let (_, _, lines) = w.run(build(&["refused"]));
    assert_eq!(text(&lines[3], "wrong"), "0", "refused, and the tests fail: rightly");
    assert_eq!(text(&lines[3], "false_refusals"), "0");

    let (passed, out, lines) = w.run(build(&["declared"]));
    assert!(passed, "the row names the test that changes: {out}");
    assert_eq!(text(&lines[4], "wrong"), "0");
    assert_eq!(text(&lines[4], "expected_unused"), "[]");
    fs::remove_file(w.f.path("breaks")).unwrap();
    let (_, _, lines) = w.run(build(&["declared"]));
    assert_eq!(text(&lines[5], "expected_unused"), "[\"T1:S.a\"]");
}

/// `spec/harness.md` §6.7.4: the inverse runs over the image the run gave,
/// and only the source's own bytes pass.
#[test]
fn wp592_a_round_trip_passes_only_when_the_sources_come_back() {
    let w = World::new("scorecard-round-trip");
    w.slip();
    let trip = |name: &str, inverse: &str| Options {
        rows: rows(&[name]),
        round_trip: vec![inverse.to_owned()],
        ..Options::default()
    };
    let (passed, out, lines) = w.run(trip("right", "-DNAME=\"back\""));
    assert!(passed, "{out}");
    assert_eq!(text(&lines[0], "round_trip.outcome"), "\"identical\"");
    assert_eq!(text(&lines[0], "round_trip.applied"), "1");
    let log = fs::read_to_string(w.f.path("log")).unwrap();
    let maps: Vec<&str> = log.lines().filter(|l| l.starts_with("map ")).collect();
    assert_eq!(maps.len(), 2, "{log}");
    assert!(maps[0].contains("NAME=\"right\"") && maps[1].contains("NAME=\"back\""), "{log}");
    assert!(maps[1].contains("/image/src") && !maps[0].contains("/image/src"), "{log}");
    let source = fs::read_to_string(w.f.path("corpus/mini/src/a.cpp")).unwrap();
    assert_eq!(source, "int a = 1;\n", "the corpus is not written");

    let (passed, _, lines) = w.run(trip("right", "-DNAME=\"refused\""));
    assert!(!passed);
    assert_eq!(text(&lines[1], "round_trip.outcome"), "\"inverse_not_accepted\"");
    assert_eq!(text(&lines[1], "round_trip.inverse_state"), "\"not_verified\"");

    fs::write(w.f.path("back.wrong"), "").unwrap();
    let (passed, out, lines) = w.run(trip("right", "-DNAME=\"back\""));
    assert!(!passed, "{out}");
    assert_eq!(text(&lines[2], "round_trip.outcome"), "\"differs\"");
    assert_eq!(text(&lines[2], "round_trip.differ"), "1");
    assert_eq!(text(&lines[2], "passed"), "false");
}

#[test]
fn wp592_an_unknown_row_is_a_usage_error() {
    let w = World::new("scorecard-unknown");
    let o = Options { rows: rows(&["nope"]), ..Options::default() };
    match scorecard::run(&w.repo, &o, &w.env, &mut Vec::new()) {
        Err(Failure::Usage(e)) => assert!(e.contains("no row `nope`"), "{e}"),
        other => panic!("{other:?}"),
    }
}
