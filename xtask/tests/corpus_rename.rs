//! `cargo xtask corpus rename` (`spec/harness.md` §6.5).
//!
//! A toy corpus `tiny` (three units under `src/`, a `.git` that is not
//! copied, a symbolic link and a subdirectory), stamped as configured, and
//! stand-ins written by the test: a `slip` whose `rename --patch` prints
//! the lines of a store the test made with `slip_exec::store` and copies a
//! fixed patch, whose `reduce` prints an edit set id, and whose `rename
//! --write` undoes the patch in the owned copy (`patch -R`); a clang
//! (`fakecc`, `fakecxx`) that rejects the units listed in files, always or
//! only through `-ivfsoverlay`; and `cmake` and `make` that write a build
//! tree and log their calls. The patch is applied by the real `patch`.
//!
//! No helper here makes a hard link: the stand-ins copy with `cp` and
//! `patch` (which writes new files), and the copy under test is checked to
//! have one link per file.

#![cfg(target_os = "linux")]
#![allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::format_push_string,
    reason = "a test sets up a store and reads a transcript of lines built as text"
)]

#[path = "common/build_env.rs"]
mod build_fixture;
mod common;

use common::Fixture;
use slip_exec::store::{Access, Object, Store};
use slip_model::digests::{self, Digests, Group, GroupClass};
use slip_model::edits::{MacroSite, Reason};
use slip_model::editset::{Cause, EditSet, Refusal, SetState};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::result::{self, Category, Residue, RunVerdict, State, Tally, TransformResult};
use slip_model::transform_run::{Step, StepName, TransformRun};
use slip_model::{
    Command as Cmd, Configuration, Counter, Digest, End, Excluded, FileRef, Job, Language,
    Observer, Origin, Outcome as ShardOutcome, Phase, Plan, Reason as PlanReason, Run, RunRecord,
    Shard, Status, formats,
};
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use xtask::corpus::build_env::{BuildEnv, Jobserver};
use xtask::corpus::rename::{self, Env};
use xtask::corpus::rows::{self, ExpectedExcluded, ExpectedUnparsed};
use xtask::corpus::{self, Layout};
use xtask::invariants::Failure;

const KILN_ROWS: &str = "[tiny_project]\nurl = \"https://example.org/tiny.git\"\ntag = \"v1.0\"\n";
const CORPORA: &str = "[tiny]\nkiln = \"tiny_project\"\ncxx_std = 17\nbuild_type = \"Release\"\n\
     c_compiler = \"fakecc\"\ncxx_compiler = \"fakecxx\"\nconfigure = []\ngenerate = [\"gen\"]\n";

const PRE: &str = "namespace lib {\nint f();\n}\nint g() { return lib::f(); }\n";
const POST: &str = "namespace lib {\nint h();\n}\nint g() { return lib::h(); }\n";
const PATCH: &str = "--- a.cpp\n+++ a.cpp\n@@ -1,4 +1,4 @@\n namespace lib {\n-int f();\n+int h();\n }\n\
     -int g() { return lib::f(); }\n+int g() { return lib::h(); }\n";
const STARTED: u64 = 1_800_000_000_000_000_000;
const RESULT_FILE: &str = "repo/bench/results/tiny.rename.lib.f.json";

/// The stand-in `slip`.
const SLIP: &str = r#"#!/bin/sh
[ "$1" = --probe ] && exit 0
D=@DIR@
cmd=$1
shift
echo "$cmd $*" >> "$D/log"
patch=
owned=
write=
store=
while [ $# -gt 0 ]; do
  case "$1" in
    --patch|--candidate-patch) patch=$2; shift ;;
    --owned) owned=$2; shift ;;
    --store) store=$2; shift ;;
    --write) write=1 ;;
  esac
  shift
done
case "$cmd" in
  --version)
    echo "slip 0.0.0 (kiln 1.3.0)"
    exit 0 ;;
  plan)
    echo "plan $(cat "$D/census.plan")"
    exit 0 ;;
  parse)
    [ -e "$D/census.fail" ] && exit 3
    mkdir -p "$store"
    cp -r "$D/census.store/." "$store/"
    echo "plan $(cat "$D/census.plan")"
    echo "run $store/$(cat "$D/census.run")"
    exit 0 ;;
  rename)
    [ -e "$D/rename.fail" ] && exit 3
    if [ -n "$write" ]; then
      if [ ! -e "$D/back.broken" ]; then
        (cd "$owned" && patch -R -p0 --batch --no-backup-if-mismatch -i "$D/patch" > /dev/null) || exit 9
      fi
      echo "state verified"
      echo "written 1 file(s)"
      exit 0
    fi
    if [ -e "$D/patch" ]; then cp "$D/patch" "$patch" || exit 9; fi
    cat "$D/rename.out"
    exit $(cat "$D/rename.status") ;;
  reduce)
    if [ -e "$D/reduce.edits" ]; then echo "edits $(cat "$D/reduce.edits")"; else echo "edits $(cat "$D/edits")"; fi
    echo "state accepted"
    exit 0 ;;
  toolchain)
    [ -e "$D/toolchain.fail" ] && { echo "toolchain probe failed" >&2; exit 3; }
    cxx=$(cat "$D/toolchain.clangxx")
    # The four search lists the stand-in clang reports, or the ones a test
    # wrote (the real clang's, for a real judge).
    if [ -e "$D/toolchain.search" ]; then
      search=$(cat "$D/toolchain.search")
    else
      search='@SEARCH@'
    fi
    printf '{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/opt/fake-llvm","llvm_major":19,"clangxx":"%s","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/opt/fake-res","search":%s}\n' "$cxx" "$search"
    exit 0 ;;
esac
exit 99
"#;

/// The stand-in clang: with `-v` (every judge run has it) reports a
/// version 19 banner and its real directory as `InstalledDir:` (as clang
/// does; `installed.wrong` names another directory for the units it lists,
/// `installed.none` lists units that report none and exit 1); answers the
/// identity probes (`empty.cpp`) with the search lists of the stand-in
/// `slip toolchain`; rejects the units named in `reject` always and
/// those in `reject.after` only with `-ivfsoverlay`; crashes on units
/// listed in `crash` (exit 139 on both), `crash.before` / `crash.after`
/// (exit 139 on pre/post), `crash.text` / `crash.signal_text` (exit 1 with
/// clang crash text on stderr), or `crash.signal` (killed by SIGSEGV).
const CLANG: &str = r#"#!/bin/sh
[ "$1" = --probe ] && exit 0
D=@DIR@
vfs=
file=
syntax=
no_crash=
no_default_config=
verbose=
libcxx=
nobuiltin=
while [ $# -gt 0 ]; do
  case "$1" in
    -ivfsoverlay) vfs=$2; shift ;;
    -fsyntax-only) syntax=1 ;;
    -fno-crash-diagnostics) no_crash=1 ;;
    --no-default-config) no_default_config=1 ;;
    -v) verbose=1 ;;
    -stdlib=libc++) libcxx=1 ;;
    -nobuiltininc) nobuiltin=1 ;;
    *.c|*.cpp) file=${1##*/} ;;
  esac
  shift
done
[ -n "$syntax" ] || exit 8
# Missing case files select no units. Skip grep in that common case.
listed() {
  [ -f "$D/$1" ] && grep -qx "$file" "$D/$1" 2>/dev/null
}
case "$file" in
  build-probe.c|build-probe.cpp)
    [ -n "$verbose" ] && [ -z "$no_default_config" ] && [ "$CLANG_NO_DEFAULT_CONFIG" = 1 ] || exit 11
    driver=$(readlink -f "$0")
    printf 'InstalledDir: %s\n' "${driver%/*}" >&2
    printf '%s\n' "$file" >> "$D/build-probe.log"
    if listed build.config; then
      printf 'Configuration file: /x/clang++.cfg\n' >&2
    fi
    exit 0 ;;
esac
[ -n "$no_crash" ] || exit 9
if [ -n "$verbose" ]; then
  echo "clang version 19.1.7 (stand-in)" >&2
  if listed installed.none; then
    echo "clang: error: no installation" >&2
    exit 1
  fi
  driver=$(readlink -f "$0")
  inst=${driver%/*}
  if [ -e "$D/installed.wrong" ] && listed installed.wrong.units; then
    inst=$(cat "$D/installed.wrong")
  fi
  printf 'InstalledDir: %s\n' "$inst" >&2
  if listed config.units; then
    printf 'Configuration file: /x/clang++.cfg\n' >&2
  fi
fi
if [ "$file" = empty.cpp ]; then
  # An identity probe (in its own scratch TMPDIR).
@PROBE@  echo "probe" >> "$D/probe.log"
  exit 0
fi
case "$TMPDIR" in
  */rename/accept-tmp) ;;
  *) exit 10 ;;
esac
: > "$TMPDIR/touched-$file"
[ -n "$vfs" ] && [ ! -f "$vfs" ] && exit 7
echo "$file ${vfs:+post}" >> "$D/clang.log"
if listed crash; then
  echo "clang: error: clang frontend command failed with exit code 139" >&2
  exit 139
fi
if [ -z "$vfs" ] && listed crash.before; then
  echo "clang: error: clang frontend command failed with exit code 139" >&2
  exit 139
fi
if [ -n "$vfs" ] && listed crash.after; then
  echo "clang: error: clang frontend command failed with exit code 139" >&2
  exit 139
fi
if listed crash.text; then
  echo "PLEASE submit a bug report to https://github.com/llvm/llvm-project/issues/" >&2
  exit 1
fi
if listed crash.signal_text; then
  echo "clang: error: clang frontend command failed due to signal" >&2
  exit 1
fi
if listed crash.signal; then
  kill -SEGV $$
fi
if listed reject; then echo "$file:1:1: error: always" >&2; exit 1; fi
if [ -n "$vfs" ] && listed reject.after; then
  echo "$file:2:5: error: use of undeclared identifier 'h'" >&2; exit 1
fi
exit 0
"#;

const CMAKE: &str = r#"#!/bin/sh
[ "$1" = --probe ] && exit 0
D=@DIR@
echo "cmake $*" >> "$D/log"
cat /proc/$$/environ > "$D/cmake.env"
while [ $# -gt 0 ]; do case "$1" in -B) shift; B="$1";; esac; shift; done
[ -e "$D/cmake.fail" ] && { echo "CMake Error: failing"; exit 1; }
mkdir -p "$B/CMakeFiles/gen.dir"
printf 'gen: CMakeFiles/gen.dir/rule\n' > "$B/CMakeFiles/Makefile2"
printf 'gen: CMakeFiles/gen\n' > "$B/CMakeFiles/gen.dir/build.make"
printf 'extra.h: gen\n' >> "$B/CMakeFiles/gen.dir/build.make"
if [ -e "$D/back.bad_db" ]; then cp "$D/back.bad_db" "$B/compile_commands.json"; else echo "[]" > "$B/compile_commands.json"; fi
R="$B/.cmake/api/v1/reply"
if [ -e "$B/.cmake/api/v1/query/codemodel-v2" ]; then
  mkdir -p "$R"
  printf '{"reply":{"codemodel-v2":{"jsonFile":"codemodel.json"}}}' > "$R/index-1.json"
  printf '{"configurations":[{"targets":[{"id":"t1","jsonFile":"t1.json"}]}]}' > "$R/codemodel.json"
  printf '{"name":"FakeTests","type":"EXECUTABLE","artifacts":[{"path":"unittests/FakeTests"}]}' > "$R/t1.json"
fi
"#;

const MAKE: &str = r#"#!/bin/sh
[ "$1" = --probe ] && exit 0
D=@DIR@
echo "make $*" >> "$D/log"
case "$1" in -f) step=file;; *) step=$1;; esac
cat /proc/$$/environ > "$D/make-$step.env"
if [ "$step" = file ]; then touch "$3"; fi
[ -e "$D/make.fail" ] && { echo "a.cpp:2:5: error: failing"; exit 2; }
if [ "$step" = FakeTests ]; then
  mkdir -p unittests
  {
    echo '#!/bin/sh'
    echo 'f=[]; s=0'
    echo "[ -e $D/tests.fail ] && { f='[{\"failure\":\"x\"}]'; s=1; }"
    echo 'printf "{\"testsuites\":[{\"name\":\"S\",\"testsuite\":[{\"name\":\"t\",\"status\":\"RUN\",\"result\":\"COMPLETED\",\"failures\":%s}]}]}" "$f" > "${1#--gtest_output=json:}"'
    echo 'exit $s'
  } > unittests/FakeTests
  chmod +x unittests/FakeTests
fi
exit 0
"#;

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn id(bytes: &[u8]) -> Digest {
    formats::content_id(bytes).unwrap()
}

/// A refused edit set with one `no_edit` refusal and `counters` (the
/// result is read on its own, so the stand-in needs no edits).
fn edit_set(plan: Digest, counters: Vec<Counter>) -> EditSet {
    EditSet {
        scheme: 1,
        plan,
        round: 1,
        transform: d(0x22),
        basis: d(0x03),
        // An edit set with no edit is `refused`; the result is read on
        // its own, so the stand-in needs no edits.
        state: SetState::Refused,
        files: Vec::new(),
        subjects: Vec::new(),
        rules: Vec::new(),
        edits: Vec::new(),
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        refusals: vec![Refusal {
            cause: Cause::NoEdit,
            file: None,
            lo: 0,
            hi: 0,
            reason: Reason::None,
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 0,
            first: Vec::new(),
        }],
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: Vec::new(),
        counters,
        instances: Vec::new(),
        unresolved_reasons: Vec::new(),
        insertions: slip_model::editset::SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    }
}

/// What a run's store holds and prints: the state, the counters of the
/// edit set, the transform run record's wall time, any non-`ok` map shard
/// outcomes by source filename (`a.cpp`, `b.cpp`, `bad.cpp`), any plan
/// exclusions, and whether to omit the map run record from `TransformRun`.
#[derive(Clone)]
struct Run1 {
    state: State,
    counters: Vec<(&'static str, u64)>,
    wall_ns: u64,
    started: u64,
    map_outcomes: Vec<(&'static str, Status, &'static str)>,
    excluded: Vec<Excluded>,
    no_map_run: bool,
    extra_argv: Vec<Vec<u8>>,
}

impl Run1 {
    fn of(state: State) -> Run1 {
        Run1 {
            state,
            counters: vec![("edits.kept", 1), ("edits.planned", 2)],
            wall_ns: 5_000_000,
            started: STARTED,
            map_outcomes: Vec::new(),
            excluded: Vec::new(),
            no_map_run: false,
            extra_argv: Vec::new(),
        }
    }
}

struct World {
    f: Fixture,
    /// The real path of the corpus's `src/`.
    src: PathBuf,
}

impl World {
    fn new(tag: &str) -> World {
        World::with_corpora(tag, CORPORA)
    }

    fn with_corpora(tag: &str, corpora: &str) -> World {
        let f = Fixture::empty(tag);
        f.write("repo/bench/corpora.toml", corpora);
        f.write("repo/kiln/scripts/oss/projects.toml", KILN_ROWS);
        let c = rows::parse(corpora, KILN_ROWS).unwrap().remove(0);
        let layout = Layout::new(&f.path("corpora"), "tiny");
        f.write("corpora/tiny/src/a.cpp", PRE);
        f.write("corpora/tiny/src/b.cpp", "int b() { return 1; }\n");
        f.write("corpora/tiny/src/bad.cpp", "int bad( {\n");
        f.write("corpora/tiny/src/sub/c.h", "#pragma once\n");
        f.write("corpora/tiny/src/.git/HEAD", "ref: refs/heads/main\n");
        std::os::unix::fs::symlink("sub/c.h", layout.src.join("link.h")).unwrap();
        std::fs::set_permissions(
            layout.src.join("bad.cpp"),
            std::fs::Permissions::from_mode(0o640),
        )
        .unwrap();
        std::fs::create_dir_all(&layout.build).unwrap();
        let src = std::fs::canonicalize(&layout.src).unwrap();
        let commit = "c".repeat(40);
        std::fs::write(layout.fetch_stamp(), corpus::fetch_stamp(&c, &commit)).unwrap();
        let cstamp = corpus::configure_stamp(&commit, &["-S".to_owned()]);
        std::fs::write(layout.configure_stamp(), &cstamp).unwrap();
        std::fs::write(layout.generate_stamp(), corpus::generate_stamp(&cstamp, &c.generate))
            .unwrap();
        let db = Value::Array(
            ["a.cpp", "b.cpp", "bad.cpp"]
                .iter()
                .map(|m| {
                    Value::Object(vec![
                        ("directory".to_owned(), Value::Str(src.display().to_string())),
                        ("file".to_owned(), Value::Str(src.join(m).display().to_string())),
                        (
                            "arguments".to_owned(),
                            Value::Array(vec![
                                Value::Str("clang++".to_owned()),
                                Value::Str("-std=c++17".to_owned()),
                                Value::Str(src.join(m).display().to_string()),
                            ]),
                        ),
                    ])
                })
                .collect(),
        );
        std::fs::write(layout.database(), json::write_pretty(&db).unwrap()).unwrap();
        std::fs::create_dir_all(f.path("fake")).unwrap();
        let dir = f.path("fake").display().to_string();
        for (name, text) in [("slip", SLIP), ("fakecxx", CLANG), ("cmake", CMAKE), ("make", MAKE)] {
            let p = f.path(&format!("bin/{name}"));
            let text = text
                .replace("@DIR@", &dir)
                .replace("@SEARCH@", &common::standin_search_json())
                .replace("@PROBE@", &common::standin_probe_sh());
            common::write_executable(&p, text).unwrap();
        }
        // Mirror real LLVM (`clang-19` and `clang++-19` both symlink to the same
        // multicall `clang` binary) so `corpus::judge::identify` accepts both.
        std::os::unix::fs::symlink("fakecxx", f.path("bin/fakecc")).unwrap();
        let fakecxx_real = std::fs::canonicalize(f.path("bin/fakecxx")).unwrap();
        std::fs::write(f.path("fake/toolchain.clangxx"), fakecxx_real.to_string_lossy().as_bytes())
            .unwrap();
        std::fs::write(f.path("fake/patch"), PATCH).unwrap();
        World { f, src }
    }

    fn dir(&self) -> PathBuf {
        self.f.path("corpora/tiny")
    }

    fn store(&self) -> PathBuf {
        self.dir().join("slip-store")
    }

    fn plan(&self) -> Plan {
        let observers = ["a.cpp", "b.cpp", "bad.cpp"]
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let main = self.src.join(m).display().to_string().into_bytes();
                let command = Cmd {
                    directory: self.src.display().to_string().into_bytes(),
                    argv: vec![b"clang++".to_vec(), b"-std=c++17".to_vec(), main.clone()],
                    env: vec![],
                };
                Observer {
                    id: command.observer_id(),
                    command,
                    language: Language::Cxx,
                    main: FileRef { path: main, size: 3 - i as u64, content: d(i as u8) },
                    cost_hint: 300 - 100 * i as u64,
                    origins: vec![Origin { configuration: 0, entry: i as u64 }],
                }
            })
            .collect();
        Plan {
            closed_world: false,
            tool_slip: "0.0.0".into(),
            tool_kiln: "1.3.0".into(),
            configurations: vec![Configuration {
                name: "default".into(),
                database: FileRef {
                    path: self
                        .dir()
                        .join("build/compile_commands.json")
                        .display()
                        .to_string()
                        .into_bytes(),
                    size: 3,
                    content: d(9),
                },
            }],
            observers,
            excluded: vec![],
        }
    }

    /// Publishes the records of a `slip rename` run into the corpus's
    /// store and writes the lines the stand-in prints; returns the edit
    /// set id.
    fn records(&self, r: &Run1) -> Digest {
        self.records_with_plan(r, self.plan())
    }

    fn records_with_plan(&self, r: &Run1, mut plan_obj: Plan) -> Digest {
        let st = Store::open(&self.store(), Access::Exclusive).unwrap();
        if !r.extra_argv.is_empty() {
            for o in &mut plan_obj.observers {
                let last = o.command.argv.pop().unwrap();
                o.command.argv.extend(r.extra_argv.iter().cloned());
                o.command.argv.push(last);
                o.id = o.command.observer_id();
            }
        }
        plan_obj.excluded.clone_from(&r.excluded);
        let plan = st.publish_plan(&plan_obj.to_bytes()).unwrap();
        let refused = r.state == State::Refused;
        let mut counters: Vec<Counter> =
            r.counters.iter().map(|(n, v)| Counter { name: (*n).into(), value: *v }).collect();
        counters.sort_by(|a, b| a.name.cmp(&b.name));
        let set = edit_set(plan, counters);
        let set_bytes = set.to_bytes();
        let set_id = st.publish_object(Object::EditSet, &set_bytes).unwrap();
        let overlay = (!refused).then(|| {
            let o = Overlay {
                edits: set_id,
                files: vec![OverlayFile {
                    path: self.src.join("a.cpp").display().to_string().into_bytes(),
                    pre: Content {
                        size: PRE.len() as u64,
                        content: content_digest(PRE.as_bytes()),
                    },
                    post: Content {
                        size: POST.len() as u64,
                        content: content_digest(POST.as_bytes()),
                    },
                    spans: Vec::new(),
                }],
                spellings: Vec::new(),
                heads: Vec::new(),
                spelling_roles: Vec::new(),
                residue: Vec::new(),
            };
            st.publish_blob(POST.as_bytes()).unwrap();
            st.publish_object(Object::Overlay, &o.to_bytes()).unwrap()
        });
        let (verdict, tally) = match r.state {
            State::Refused => (None, Tally { selected: 3, ..Tally::default() }),
            State::NotVerified => (
                Some(RunVerdict::NotVerified),
                Tally { selected: 3, verified: 2, mismatch: 1, ..Tally::default() },
            ),
            State::Incomplete => (
                Some(RunVerdict::Incomplete),
                Tally { selected: 3, verified: 2, failed: 1, ..Tally::default() },
            ),
            _ => {
                (Some(RunVerdict::Verified), Tally { selected: 3, verified: 3, ..Tally::default() })
            }
        };
        let residue = if r.state == State::VerifiedWithResidue {
            vec![Residue {
                category: Category::Mention,
                file: self.src.join("b.cpp").display().to_string().into_bytes(),
                lo: 0,
                hi: 1,
                line: 1,
                column: 1,
                reasons: 0,
            }]
        } else {
            Vec::new()
        };
        let mut res = TransformResult {
            unparsed_observers: Vec::new(),
            allowance_unused: Vec::new(),
            unverified_by_unparsed: Vec::new(),
            scheme: 1,
            plan,
            round: 1,
            transform: d(0x22),
            edits: set_id,
            declared: (!refused).then_some(d(0x44)),
            overlay,
            state: r.state,
            partial: false,
            allow_unparsed: false,
            verdict,
            tally,
            agreement: Vec::new(),
            unused: Vec::new(),
            spellings: result::Spellings { obligations: 0, passed: 0, failed: Vec::new() },
            residue,
            exempt: Vec::new(),
            tokens: result::Tokens::default(),
            unwitnessed_patterns: Vec::new(),
            run_reasons: Vec::new(),
            limits: Vec::new(),
        };
        if r.state == State::VerifiedByOutcome {
            // The by-outcome fixture has one compared observer. The others have
            // map diagnostics, each with an explicit allowance.
            res.verdict = Some(RunVerdict::NotVerified);
            res.allow_unparsed = true;
            for (name, _, message) in &r.map_outcomes {
                let main = self.src.join(name).as_os_str().as_encoded_bytes().to_vec();
                let o = plan_obj.observers.iter().find(|o| o.main.path == main).unwrap();
                res.unparsed_observers.push(result::UnparsedObserver {
                    observer: o.id,
                    main,
                    diagnostic: (*message).to_owned(),
                    withheld: None,
                });
            }
            let unparsed = res.unparsed_observers.len() as u64;
            res.tally = Tally {
                selected: 1 + unparsed,
                unparsed,
                mismatch: 1,
                by_outcome: 1,
                ..Tally::default()
            };
        }
        let res_id = st.publish_object(Object::Result, &res.to_bytes()).unwrap();
        let phase = |phase: Phase, started: u64, rss: u64| {
            let jobs: Vec<Job> = if phase == Phase::Map {
                plan_obj
                    .observers
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let main = String::from_utf8_lossy(&o.main.path);
                        let (status, msg) = r
                            .map_outcomes
                            .iter()
                            .find(|(name, _, _)| main.ends_with(&format!("/{name}")))
                            .map_or((Status::Ok, ""), |(_, st, m)| (*st, *m));
                        let sh = Shard {
                            observer: o.id,
                            phase: Phase::Map,
                            round: 1,
                            outcome: ShardOutcome {
                                status,
                                errors: u64::from(status != Status::Ok),
                                warnings: 0,
                                message: msg.to_owned(),
                            },
                            inputs: (status != Status::Failed).then(Vec::new),
                            counters: Vec::new(),
                            digests: None,
                            verdict: None,
                            edits: None,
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
                            coverage: None,
                        };
                        let sh_bytes = sh.to_bytes();
                        let sh_id = id(&sh_bytes);
                        st.publish_shard(&plan, Phase::Map, 1, &o.id, &sh_bytes).unwrap();
                        Job {
                            observer: o.id,
                            attempt: 1,
                            end: End::Completed,
                            shard: Some(sh_id),
                            verify: None,
                            queued_ns: 0,
                            wall_ns: 1_000,
                            cpu_ns: if i == 0 { 7_000 } else { 0 },
                            peak_rss: rss,
                            estimate: 1 << 20,
                        }
                    })
                    .collect()
            } else {
                vec![Job {
                    observer: plan_obj.observers[0].id,
                    attempt: 1,
                    end: End::Completed,
                    shard: None,
                    verify: None,
                    queued_ns: 0,
                    wall_ns: 1_000,
                    cpu_ns: 7_000,
                    peak_rss: rss,
                    estimate: 1 << 20,
                }]
            };
            let rec = RunRecord {
                run: Run {
                    tool_slip: "0.0.0".into(),
                    tool_kiln: "1.3.0".into(),
                    plan,
                    phase,
                    round: 1,
                    started_unix_ns: started,
                    wall_ns: 2_000_000,
                    cores: 4,
                    workers_max: 2,
                    memory_budget: 0,
                    peak_rss_sum: rss * 3,
                },
                jobs,
            };
            let bytes = rec.to_bytes();
            st.publish_run(&plan, phase, 1, started, &bytes).unwrap();
            id(&bytes)
        };
        let map = (!r.no_map_run).then(|| phase(Phase::Map, r.started + 1, 1 << 20));
        let verify = (!refused).then(|| phase(Phase::Verify, r.started + 2, 2 << 20));
        let step = |name, run| Step { name, wall_ns: r.wall_ns / 4, cpu_ns: 1, peak_rss: 9, run };
        let mut steps = vec![
            step(StepName::Plan, None),
            step(StepName::Map, map),
            step(StepName::Reduce, None),
        ];
        if let Some(v) = verify {
            steps.push(step(StepName::Verify, Some(v)));
        }
        steps.push(step(StepName::Conclude, None));
        let tr = TransformRun {
            tool_slip: "0.0.0".into(),
            tool_kiln: "1.3.0".into(),
            plan,
            round: 1,
            transform: d(0x22),
            edits: Some(set_id),
            declared: res.declared,
            overlay,
            result: Some(res_id),
            started_unix_ns: r.started,
            wall_ns: r.wall_ns,
            steps,
        };
        st.publish_transform_run(&plan, 1, r.started, &tr.to_bytes()).unwrap();
        drop(st);
        let mut out = format!("plan {plan}\nround 1\nedits {set_id}\n");
        if let Some(o) = overlay {
            out += &format!("overlay {o}\n");
        }
        out += &format!("result {res_id}\nstate {}\n", r.state.name());
        if !refused {
            out += &format!("patch {}\n", self.dir().join("rename/lib.f.patch").display());
        }
        let status = match r.state {
            State::Verified => 0,
            State::Incomplete => 4,
            _ => 1,
        };
        if refused {
            let _ = std::fs::remove_file(self.f.path("fake/patch"));
        }
        std::fs::write(self.f.path("fake/rename.out"), out).unwrap();
        std::fs::write(self.f.path("fake/rename.status"), status.to_string()).unwrap();
        std::fs::write(self.f.path("fake/edits"), set_id.to_string()).unwrap();
        self.seed_census(0);
        set_id
    }

    /// Seeds the stand-in's census store: `indeterminate` keys of cause
    /// `unsupported` on the first observer (0 = clean).
    fn seed_census(&self, indeterminate: u64) {
        let store_dir = self.f.path("fake/census.store");
        let _ = std::fs::remove_dir_all(&store_dir);
        let st = Store::open(&store_dir, Access::Exclusive).unwrap();
        let p = self.plan();
        let plan_id = st.publish_plan(&p.to_bytes()).unwrap();
        let mut jobs = Vec::new();
        for (i, o) in p.observers.iter().enumerate() {
            let k = if i == 0 { indeterminate } else { 0 };
            let mut counters = vec![Counter { name: "digest.indeterminate".into(), value: k }];
            if k > 0 {
                counters
                    .push(Counter { name: "digest.indeterminate.unsupported".into(), value: k });
                counters.push(Counter {
                    name: "digest.cause.unsupported.exprkind.cxxreflectexpr".into(),
                    value: k,
                });
            }
            counters.sort();
            let groups = vec![Group {
                class: GroupClass::Tu,
                file: vec![],
                count: k.max(1),
                indeterminate: k,
                digest: d(1),
                units: None,
            }];
            let sh = Shard {
                observer: o.id,
                phase: Phase::Map,
                round: 0,
                outcome: ShardOutcome {
                    status: Status::Ok,
                    errors: 0,
                    warnings: 0,
                    message: String::new(),
                },
                inputs: Some(Vec::new()),
                counters,
                digests: Some(Digests {
                    scheme: digests::SCHEME,
                    tu: digests::tu_digest(&groups),
                    groups,
                    alt: None,
                }),
                verdict: None,
                edits: None,
                binding: None,
                rule_use: None,
                spellings: None,
                names: Some(slip_model::names::Names::default()),
                negatives: Some(Vec::new()),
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
                coverage: None,
            };
            let bytes = sh.to_bytes();
            let sid = id(&bytes);
            st.publish_shard(&plan_id, Phase::Map, 0, &o.id, &bytes).unwrap();
            jobs.push(Job {
                observer: o.id,
                attempt: 1,
                end: End::Completed,
                shard: Some(sid),
                verify: None,
                queued_ns: 0,
                wall_ns: 1_000,
                cpu_ns: 1_000,
                peak_rss: 1 << 20,
                estimate: 1 << 20,
            });
        }
        let rec = RunRecord {
            run: Run {
                tool_slip: "0.0.0".into(),
                tool_kiln: "1.3.0".into(),
                plan: plan_id,
                phase: Phase::Map,
                round: 0,
                started_unix_ns: STARTED,
                wall_ns: 1_000,
                cores: 4,
                workers_max: 2,
                memory_budget: 1 << 30,
                peak_rss_sum: 0,
            },
            jobs,
        };
        st.publish_run(&plan_id, Phase::Map, 0, STARTED, &rec.to_bytes()).unwrap();
        let rel = st
            .run_path(&plan_id, Phase::Map, 0, STARTED)
            .strip_prefix(&store_dir)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        drop(st);
        std::fs::write(self.f.path("fake/census.plan"), plan_id.to_string()).unwrap();
        std::fs::write(self.f.path("fake/census.run"), rel).unwrap();
    }

    fn env(&self) -> Env {
        let path = format!("{}:/usr/bin:/bin", self.f.path("bin").display());
        Env {
            corpus_dir: Some(self.f.path("corpora").into()),
            target_dir: None,
            path: Some(path.into()),
            makeflags: None,
        }
    }

    fn run(&self, args: &[&str]) -> (Result<bool, Failure>, String) {
        self.run_env(args, &self.env())
    }

    fn run_env(&self, args: &[&str], env: &Env) -> (Result<bool, Failure>, String) {
        let mut a: Vec<String> = vec!["tiny".to_owned()];
        a.extend(["--from", "lib::f", "--to", "h"].iter().map(|s| (*s).to_owned()));
        a.extend(args.iter().map(|s| (*s).to_owned()));
        a.extend(["--slip".to_owned(), self.f.path("bin/slip").display().to_string()]);
        let mut out = Vec::new();
        let r = rename::run(&self.f.path("repo"), &a, env, &mut out);
        (r, String::from_utf8(out).unwrap())
    }

    fn run_build_cli(
        &self,
        vars: std::collections::BTreeMap<OsString, OsString>,
    ) -> std::process::Output {
        std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args([
                "corpus", "rename", "tiny", "--from", "lib::f", "--to", "h", "--build", "--slip",
            ])
            .arg(self.f.path("bin/slip"))
            .env_clear()
            .envs(vars)
            .env("CARGO_MANIFEST_DIR", self.f.path("repo/xtask"))
            .env("SLIP_CORPUS_DIR", self.f.path("corpora"))
            .env("PATH", self.env().path.unwrap())
            .output()
            .unwrap()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.f.path("fake/log")).unwrap_or_default()
    }

    fn result_file(&self) -> Value {
        json::parse(&std::fs::read(self.f.path(RESULT_FILE)).unwrap()).unwrap()
    }
}

/// `patch` and `df`, which `--build` runs for real (gate prerequisites, WP-240).
fn tools_present() -> bool {
    let path = std::env::var_os("PATH");
    for tool in ["patch", "df"] {
        assert!(
            corpus::find_tool(tool, path.as_deref()).is_ok(),
            "`{tool}` is required on PATH (checked by `cargo xtask ci` preflight)"
        );
    }
    true
}

/// The `check …` lines of `out`, in order.
fn checks(out: &str) -> Vec<&str> {
    out.lines().filter(|l| l.starts_with("check ")).collect()
}

/// The position of the first line of `out` that starts with `prefix`.
fn at(out: &str, prefix: &str) -> usize {
    out.lines()
        .position(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` in\n{out}"))
}

// §6.5: a rename that verifies, with every check, runs the checks in
// order (each step's start and end printed), uses `--candidate-patch` and never
// `--write` on the corpus, `--write` only on the copy, removes the copy
// and its build tree, and writes the result file.
#[test]
fn s6_5_rename_verifies() {
    if !tools_present() {
        return;
    }
    let w = World::new("rename-verifies");
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&["--accept", "--build", "-j", "2"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(c.len(), 6, "{out}");
    for (line, name) in
        c.iter().zip(["coverage", "state", "determinism", "accept", "build", "back"])
    {
        assert!(line.starts_with(&format!("check {name}: ok")), "{line}\n{out}");
    }
    assert!(c[3].contains("3 commands; 0 rejected on both"), "{}", c[3]);
    // Steps start and end in order, each check after its steps.
    let order = [
        "step rename: started",
        "step rename: done",
        "check coverage:",
        "check state:",
        "step reduce: started",
        "step reduce: done",
        "check determinism:",
        "step accept: started",
        "step accept: done",
        "check accept:",
        "step copy: started",
        "step copy: done",
        "step patch: started",
        "step patch: done",
        "step configure: started",
        "step configure: done",
        "step generate: started",
        "step generate: done",
        "step build: started",
        "step build: done",
        "check build:",
        "step back: started",
        "back| state verified",
        "step back: done",
        "step compare: started",
        "step compare: done",
        "check back:",
        "removed ",
        "counters: new",
        "result bench/results/tiny.rename.lib.f.json",
        "corpus rename: ok",
    ];
    let pos: Vec<usize> = order.iter().map(|p| at(&out, p)).collect();
    assert!(pos.windows(2).all(|p| p[0] < p[1]), "{out}");
    // The lines of `slip rename` are printed.
    assert!(out.contains("\nstate verified\n"), "{out}");
    // The calls: the pre-flight census (`--version`, `parse`), the corpus
    // rename with --candidate-patch and never --write, `reduce`, `toolchain --json`
    // (FU-2 judge identity check), `toolchain --json` again (the build's
    // identity check of both CMake drivers, fix round 1 WA-2), and the
    // inverse over the copy with --write.
    let log = w.log();
    let calls: Vec<&str> =
        log.lines().filter(|l| !l.starts_with("make ") && !l.starts_with("cmake ")).collect();
    assert_eq!(calls.len(), 7, "{log}");
    let dir = w.dir().display().to_string();
    assert!(calls[0].starts_with("--version"), "{}", calls[0]);
    assert!(calls[1].starts_with("parse --db "), "{}", calls[1]);
    assert!(calls[1].contains(&format!("--store {dir}/stores/census -j 2")), "{}", calls[1]);
    assert!(!log.contains("--allow-unparsed"), "{log}");
    let first = calls[2];
    assert!(first.starts_with("rename --from lib::f --to h --db "), "{first}");
    for word in ["--allow-residue", "--candidate-patch", "--relative-to", "-j 2"] {
        assert!(first.contains(word), "{first}");
    }
    assert!(first.contains(&format!("--owned {}", w.src.display())), "{first}");
    assert!(first.contains(&format!("--store {dir}/slip-store")), "{first}");
    assert!(!first.contains("--write"), "{first}");
    assert!(calls[3].starts_with("reduce --plan "), "{}", calls[3]);
    assert!(calls[3].contains(&format!("--store {dir}/slip-store")), "{}", calls[3]);
    assert_eq!(calls[4], "toolchain --json", "{}", calls[4]);
    assert_eq!(calls[5], "toolchain --json", "{}", calls[5]);
    let back = calls[6];
    assert!(back.starts_with("rename --from lib::h --to f --db "), "{back}");
    assert!(back.contains(&format!("{dir}/rename-build/compile_commands.json")), "{back}");
    assert!(back.contains(&format!("--owned {dir}/rename-copy")), "{back}");
    assert!(back.contains("--write"), "{back}");
    assert!(!back.contains("patch"), "{back}");
    // cmake configured the copy; make ran the generate target and `all`.
    assert!(log.contains(&format!("-S {dir}/rename-copy -B {dir}/rename-build")), "{log}");
    assert!(log.contains("make gen\n") && log.contains("make all\n"), "{log}");
    // Both trees removed; the corpus source untouched.
    assert!(!w.dir().join("rename-copy").exists());
    assert!(!w.dir().join("rename-build").exists());
    assert_eq!(std::fs::read_to_string(w.src.join("a.cpp")).unwrap(), PRE);
    assert!(w.dir().join("rename/lib.f.patch").is_file());
    // Each unit compiled on both images, through the overlay file.
    let clang = std::fs::read_to_string(w.f.path("fake/clang.log")).unwrap();
    let mut runs: Vec<&str> = clang.lines().collect();
    runs.sort_unstable();
    assert_eq!(runs, ["a.cpp ", "a.cpp post", "b.cpp ", "b.cpp post", "bad.cpp ", "bad.cpp post"]);
    let vfs = std::fs::read(w.dir().join("rename/lib.f.vfs.json")).unwrap();
    let vfs = json::parse(&vfs).unwrap();
    let root = &vfs.get("roots").unwrap().as_array().unwrap()[0];
    assert_eq!(root.get("name").unwrap().as_str(), Some(w.src.display().to_string().as_str()));
    let entry = &root.get("contents").unwrap().as_array().unwrap()[0];
    assert_eq!(entry.get("name").unwrap().as_str(), Some("a.cpp"));
    let blob = entry.get("external-contents").unwrap().as_str().unwrap();
    assert_eq!(std::fs::read_to_string(blob).unwrap(), POST);
    assert!(w.f.path(RESULT_FILE).is_file());
    assert!(!rename::new_path(&w.f.path(RESULT_FILE)).exists());
}

// WP-288 (`spec/edits.md` §8.6, `spec/harness.md` §6.5 check 5): a run
// that is not accepted fails `state`, and its candidate is built anyway:
// the build passes, so the run counts one false refusal and no `wrong`,
// in the lines and in the result file's `candidate`. `back` does not run.
#[test]
fn wp288_a_candidate_not_accepted_is_built_and_counted() {
    if !tools_present() {
        return;
    }
    let w = World::new("rename-candidate");
    w.records(&Run1::of(State::NotVerified));
    let (r, out) = w.run(&["--build", "-j", "2"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert!(c[1].starts_with("check state: FAIL (state not_verified"), "{out}");
    assert_eq!(c[2], "check determinism: not run (an earlier check failed)");
    assert!(c[4].starts_with("check build: ok"), "{out}");
    assert_eq!(c[5], "check back: not run (an earlier check failed)");
    assert!(c[4].ends_with("; no `--test`: tests not_run)"), "{out}");
    assert!(
        out.contains(
            "candidate: NOT accepted (state not_verified); build passed, tests not_run: wrong 0, \
             false refusals 0, accepted builds untested 0, refused builds untested 1"
        ),
        "{out}"
    );
    let candidate = new_candidate(&w);
    assert_eq!(candidate.get("accepted"), Some(&Value::Bool(false)));
    assert_eq!(candidate.get("build").and_then(Value::as_str), Some("passed"));
    assert_eq!(candidate.get("tests").and_then(Value::as_str), Some("not_run"));
    assert_eq!(candidate.get("judged").and_then(Value::as_str), Some("refused_builds_untested"));
    assert_eq!(candidate.get("false_refusals"), Some(&Value::Int(0)));
    assert_eq!(candidate.get("refused_builds_untested"), Some(&Value::Int(1)));
}

/// The `candidate` member of the result file written beside the one there.
fn new_candidate(w: &World) -> Value {
    let doc =
        json::parse(&std::fs::read(rename::new_path(&w.f.path(RESULT_FILE))).unwrap()).unwrap();
    doc.get("candidate").unwrap().clone()
}

// §6.5 check 5 (WP-288): `--test` builds the test binary in the copy and
// runs it. A candidate not accepted whose tests ran and passed is a false
// refusal: only there.
#[test]
fn wp288_a_candidate_not_accepted_whose_tests_pass_is_a_false_refusal() {
    if !tools_present() {
        return;
    }
    let w = World::new("rename-candidate-tested");
    w.records(&Run1::of(State::NotVerified));
    let (r, out) = w.run(&["--build", "--test", "FakeTests", "-j", "2"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert!(c[4].starts_with("check build: ok"), "{out}");
    assert!(c[4].contains("tests FakeTests passed: exit 0, 1 tests, 0 failed"), "{out}");
    assert!(w.log().contains("make FakeTests"), "{}", w.log());
    assert!(
        out.contains(
            "candidate: NOT accepted (state not_verified); build passed, tests passed: wrong 0, \
             false refusals 1, accepted builds untested 0, refused builds untested 0"
        ),
        "{out}"
    );
    let candidate = new_candidate(&w);
    assert_eq!(candidate.get("tests").and_then(Value::as_str), Some("passed"));
    assert_eq!(candidate.get("judged").and_then(Value::as_str), Some("false_refusal"));
    assert_eq!(candidate.get("false_refusals"), Some(&Value::Int(1)));
}

// §6.5 check 5 (WP-288): an accepted candidate whose test fails is
// `wrong`, and the build check fails.
#[test]
fn wp288_an_accepted_candidate_whose_test_fails_is_wrong() {
    if !tools_present() {
        return;
    }
    let w = World::new("rename-candidate-wrong");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/tests.fail"), "").unwrap();
    let (r, out) = w.run(&["--build", "--test", "FakeTests", "-j", "2"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert!(c[1].starts_with("check state: ok"), "{out}");
    assert!(c[4].starts_with("check build: FAIL"), "{out}");
    assert!(c[4].contains("tests FakeTests FAILED: exit 1, 1 tests, 1 failed"), "{out}");
    assert!(
        out.contains(
            "candidate: accepted (state verified); build passed, tests failed: wrong 1, false \
             refusals 0, accepted builds untested 0, refused builds untested 0"
        ),
        "{out}"
    );
    assert!(out.contains("corpus rename: FAILED (build"), "{out}");
    let candidate = new_candidate(&w);
    assert_eq!(candidate.get("judged").and_then(Value::as_str), Some("wrong"));
    assert_eq!(candidate.get("wrong"), Some(&Value::Int(1)));
}

// §6.5, check 1: `--expect refused` holds for a refused result, whose
// missing post-image skips the checks that need it; without `--expect` a
// refused result fails check 1 and the rest are not run.
#[test]
fn s6_5_expect_refused() {
    let w = World::new("rename-refused");
    w.records(&Run1::of(State::Refused));
    let (r, out) = w.run(&["--expect", "refused", "--accept"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(c[0], "check coverage: ok (3 of 3 observers ok, 0 not_a_compile)");
    assert_eq!(c[1], "check state: ok (refused)");
    assert!(c[2].starts_with("check determinism: ok"), "{}", c[2]);
    assert_eq!(c[3], "check accept: skipped (the result is refused: there is no post-image)");
    assert_eq!(c[4], "check build: skipped (the result is refused: there is no post-image)");
    let doc = w.result_file();
    assert_eq!(doc.get("state").unwrap().as_str(), Some("refused"));
    assert_eq!(doc.get("overlay"), Some(&Value::Null));
    // Only the map phase is measured: a refused run has no verify phase.
    let phases = doc.get("measured").unwrap().get("phases").unwrap().as_array().unwrap();
    assert_eq!(phases.len(), 1);
    assert!(!w.f.path("fake/clang.log").exists());

    let w = World::new("rename-refused-unexpected");
    w.records(&Run1::of(State::Refused));
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(c[0], "check coverage: ok (3 of 3 observers ok, 0 not_a_compile)");
    assert_eq!(
        c[1],
        "check state: FAIL (state refused, expected verified, verified_with_residue or verified_by_outcome)"
    );
    // WP-288: only `state` failed, so `build` is not stopped; a refused
    // result has no candidate to build.
    for (line, name) in c[2..].iter().zip(["determinism", "accept", "build", "back"]) {
        if name == "build" {
            assert_eq!(
                *line,
                "check build: skipped (the result is refused: there is no post-image)"
            );
        } else {
            assert_eq!(*line, format!("check {name}: not run (an earlier check failed)"));
        }
    }
    assert!(
        out.contains("candidate: NOT accepted (state refused); not built: nothing counted"),
        "{out}"
    );
    assert!(out.ends_with("corpus rename: FAILED (state)\n"), "{out}");
    // A failing run does not write the result file, only `<file>.new`.
    assert!(!w.f.path(RESULT_FILE).exists());
    assert!(rename::new_path(&w.f.path(RESULT_FILE)).is_file());
    assert!(!w.log().contains("reduce"), "{}", w.log());
}

// §6.5, check 2: a `slip reduce` that gives another edit set id fails
// determinism; the later checks are not run.
#[test]
fn s6_5_determinism_fails() {
    let w = World::new("rename-determinism");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/reduce.edits"), d(0x77).to_string()).unwrap();
    let (r, out) = w.run(&["--accept"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert!(c[0].starts_with("check coverage: ok"));
    assert!(c[1].starts_with("check state: ok"));
    assert!(
        c[2].starts_with(&format!(
            "check determinism: FAIL (`slip reduce` gave the edit set {}",
            d(0x77)
        )),
        "{}",
        c[2]
    );
    assert_eq!(c[3], "check accept: not run (an earlier check failed)");
    assert!(out.contains(&format!("reduce| edits {}", d(0x77))), "{out}");
    assert!(!w.f.path("fake/clang.log").exists());
    assert!(out.ends_with("corpus rename: FAILED (determinism)\n"), "{out}");
}

// Check 1 (`coverage`, via `perf::load`) reads the plan by id and compares it
// with the id (review of WP-161, note 7; WP-169 moves the first plan read
// from `accept` to `coverage`, while `accept` still verifies on its own
// read): a plan stored under another's id fails the check.
#[test]
fn s6_5_accept_refuses_a_plan_under_another_id() {
    let w = World::new("rename-plan-id");
    w.records(&Run1::of(State::Verified));
    let plans = w.store().join("plans");
    let name = std::fs::read_dir(&plans).unwrap().next().unwrap().unwrap().path();
    let mut other = w.plan();
    other.tool_slip = "another".into();
    std::fs::write(&name, other.to_bytes()).unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check coverage: FAIL"), "{out}");
    assert!(out.contains("the plan's content id is"), "{out}");
    assert!(out.contains("check accept: not run"), "{out}");
}

// §6.5, check 3: a unit clang rejects on both images passes; one it
// rejects only on the post-image fails, named with its first error.
#[test]
fn s6_5_accept() {
    let w = World::new("rename-accept");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/reject"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "3"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    assert!(
        out.contains("check accept: ok (3 commands; 1 rejected on both images, none otherwise)"),
        "{out}"
    );
    assert!(out.contains("accept: 3 of 3 commands"), "{out}");

    std::fs::write(w.f.path("fake/reject.after"), "b.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(
        out.contains("check accept: FAIL (1 of 3 commands end otherwise on the post-image)"),
        "{out}"
    );
    let b = w.src.join("b.cpp").display().to_string();
    assert!(
        out.contains(&format!(
            "  {b}: pre-image exit 0, post-image exit 1: b.cpp:2:5: error: use of undeclared identifier 'h'"
        )),
        "{out}"
    );
    assert!(out.contains("check build: not run"), "{out}");
}

// §6.5, the result file: its members, no absolute path, the counters,
// tally, residue and measurements of the run's records.
#[test]
fn s6_5_result_file() {
    let w = World::new("rename-file");
    w.records(&Run1::of(State::VerifiedWithResidue));
    let (r, out) = w.run(&["--kind", "function", "-j", "2"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let text = std::fs::read_to_string(w.f.path(RESULT_FILE)).unwrap();
    assert!(!text.contains(&w.f.root.display().to_string()), "{text}");
    let doc = w.result_file();
    let keys: Vec<&str> = doc.as_object().unwrap().iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "corpus",
            "pin",
            "from",
            "to",
            "kind",
            "options",
            "tool_slip",
            "tool_kiln",
            "plan",
            "round",
            "transform",
            "edits",
            "declared",
            "overlay",
            "result",
            "checks",
            "state",
            "counters",
            "tally",
            "agreement",
            "spellings",
            "residue",
            "not_plain_at_macro",
            "measured",
            "candidate"
        ]
    );
    let s = |k: &str| doc.get(k).unwrap().as_str().unwrap().to_owned();
    assert_eq!(s("corpus"), "tiny");
    assert_eq!(s("pin"), "v1.0");
    assert_eq!(s("from"), "lib::f");
    assert_eq!(s("to"), "h");
    assert_eq!(s("kind"), "function");
    assert_eq!(s("state"), "verified_with_residue");
    assert_eq!(s("tool_slip"), "0.0.0");
    let opts = doc.get("options").unwrap();
    assert_eq!(opts.get("owned").unwrap().as_array().unwrap(), &[Value::Str(".".into())]);
    assert_eq!(opts.get("jobs"), Some(&Value::Int(2)));
    assert_eq!(opts.get("accept"), Some(&Value::Bool(false)));
    assert_eq!(opts.get("skip_census"), Some(&Value::Bool(false)));
    let counters = doc.get("counters").unwrap();
    assert_eq!(counters.get("edits.planned"), Some(&Value::Int(2)));
    assert_eq!(counters.get("edits.kept"), Some(&Value::Int(1)));
    assert_eq!(doc.get("tally").unwrap().get("verified"), Some(&Value::Int(3)));
    let residue = doc.get("residue").unwrap();
    assert_eq!(residue.get("mention"), Some(&Value::Int(1)));
    assert_eq!(residue.get("dependent"), Some(&Value::Int(0)));
    let c = doc.get("checks").unwrap().as_array().unwrap();
    assert_eq!(c.len(), 6);
    assert_eq!(c[0].get("check").unwrap().as_str(), Some("coverage"));
    assert_eq!(c[0].get("outcome").unwrap().as_str(), Some("ok"));
    assert_eq!(c[1].get("check").unwrap().as_str(), Some("state"));
    assert_eq!(c[1].get("outcome").unwrap().as_str(), Some("ok"));
    assert_eq!(c[3].get("outcome").unwrap().as_str(), Some("skipped"));
    let m = doc.get("measured").unwrap();
    assert_eq!(m.get("wall_ns"), Some(&Value::Int(5_000_000)));
    let steps = m.get("steps").unwrap().as_array().unwrap();
    let names: Vec<&str> = steps.iter().map(|s| s.get("step").unwrap().as_str().unwrap()).collect();
    assert_eq!(names, ["plan", "map", "reduce", "verify", "conclude"]);
    assert_eq!(steps[0].get("peak_rss"), Some(&Value::Int(9)));
    let phases = m.get("phases").unwrap().as_array().unwrap();
    assert_eq!(phases[0].get("phase").unwrap().as_str(), Some("map"));
    assert_eq!(phases[0].get("peak_rss_max"), Some(&Value::Int(1 << 20)));
    assert_eq!(phases[1].get("peak_rss_sum"), Some(&Value::Int(3 * (2 << 20))));
    assert_eq!(phases[1].get("cpu_ns"), Some(&Value::Int(7_000)));
    let mc = m.get("checks").unwrap().as_array().unwrap();
    assert_eq!(mc.len(), 6);
    assert_eq!(mc[0].get("check").unwrap().as_str(), Some("coverage"));
}

// §6.5: the counters are compared exactly with the file there; times and
// sizes are not.
#[test]
fn s6_5_counters_compared() {
    let w = World::new("rename-counters");
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let first = std::fs::read_to_string(w.f.path(RESULT_FILE)).unwrap();

    // Another run, later and slower: the same counters pass.
    let mut slower = Run1::of(State::Verified);
    slower.started = STARTED + 1_000;
    slower.wall_ns = 9_000_000;
    // The same result: the transform run record differs only in times.
    w.records(&slower);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    assert!(out.contains("counters: the same as bench/results/tiny.rename.lib.f.json"), "{out}");
    let doc = w.result_file();
    assert_eq!(doc.get("measured").unwrap().get("wall_ns"), Some(&Value::Int(9_000_000)));

    // Another counter value fails and leaves the file.
    let mut other = Run1::of(State::Verified);
    other.counters = vec![("edits.kept", 1), ("edits.planned", 3)];
    other.started = STARTED + 2_000;
    w.records(&other);
    let before = std::fs::read_to_string(w.f.path(RESULT_FILE)).unwrap();
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(
        out.contains("counters: DIFFERENT from bench/results/tiny.rename.lib.f.json (1 member(s))"),
        "{out}"
    );
    assert!(out.contains("  counters.edits.planned: 2 -> 3"), "{out}");
    assert!(out.ends_with("corpus rename: FAILED (counters)\n"), "{out}");
    assert_eq!(std::fs::read_to_string(w.f.path(RESULT_FILE)).unwrap(), before);
    assert_ne!(before, first);
    let new =
        json::parse(&std::fs::read(rename::new_path(&w.f.path(RESULT_FILE))).unwrap()).unwrap();
    assert_eq!(new.get("counters").unwrap().get("edits.planned"), Some(&Value::Int(3)));
}

// The comparison itself: only the exact members count.
#[test]
fn s6_5_exact_differences() {
    let doc = |planned: i128, wall: i128, state: &str| {
        let o = |m: Vec<(&str, Value)>| {
            Value::Object(m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
        };
        o(vec![
            ("state", Value::Str(state.into())),
            ("counters", o(vec![("edits.planned", Value::Int(planned))])),
            ("tally", o(vec![])),
            ("measured", o(vec![("wall_ns", Value::Int(wall))])),
        ])
    };
    assert!(rename::exact_differences(&doc(2, 1, "verified"), &doc(2, 99, "verified")).is_empty());
    assert_eq!(
        rename::exact_differences(&doc(2, 1, "verified"), &doc(3, 1, "not_verified")),
        [
            "state: \"verified\" -> \"not_verified\"".to_owned(),
            "counters.edits.planned: 2 -> 3".to_owned(),
        ]
    );
}

/// Asserts the kept copy is a true copy of the source: no `.git`, the
/// link a link, the mode kept, one link per file, other inodes.
fn assert_true_copy(w: &World) {
    let copy = w.dir().join("rename-copy");
    assert!(!copy.join(".git").exists());
    assert_eq!(std::fs::read_link(copy.join("link.h")).unwrap(), Path::new("sub/c.h"));
    let m = std::fs::metadata(copy.join("bad.cpp")).unwrap();
    assert_eq!(m.permissions().mode() & 0o777, 0o640);
    for f in ["a.cpp", "b.cpp", "bad.cpp", "sub/c.h"] {
        let (a, b) =
            (std::fs::metadata(w.src.join(f)).unwrap(), std::fs::metadata(copy.join(f)).unwrap());
        assert_eq!(b.nlink(), 1, "{f}");
        assert_eq!(a.nlink(), 1, "{f}");
        assert_ne!(a.ino(), b.ino(), "{f}");
    }
}

// §6.5: a failing check keeps the copy and its build tree, printing their
// paths. Here the inverse rename does not restore the copy (back), and,
// in a second corpus, the build fails (build; back not run).
#[test]
fn s6_5_failing_check_keeps_the_copy() {
    if !tools_present() {
        return;
    }
    let w = World::new("rename-keep-back");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/back.broken"), "").unwrap();
    let (r, out) = w.run(&["--build"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check build: ok"), "{out}");
    assert!(
        out.contains(
            "check back: FAIL (the inverse rename ended verified; 1 difference(s) from the source)"
        ),
        "{out}"
    );
    assert!(out.contains("\n  a.cpp: other bytes\n"), "{out}");
    let copy = w.dir().join("rename-copy");
    let build = w.dir().join("rename-build");
    assert!(out.contains(&format!("kept {}", copy.display())), "{out}");
    assert!(out.contains(&format!("kept {}", build.display())), "{out}");
    assert_eq!(std::fs::read_to_string(copy.join("a.cpp")).unwrap(), POST);
    assert!(build.join("build.log").is_file());
    assert_true_copy(&w);
    assert_eq!(std::fs::read_to_string(w.src.join("a.cpp")).unwrap(), PRE);

    // A second run removes the kept trees of the first before it copies.
    std::fs::remove_file(w.f.path("fake/back.broken")).unwrap();
    let (r, out) = w.run(&["--build"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    assert!(
        out.contains(&format!("build: removing {} of an earlier run", copy.display())),
        "{out}"
    );
    assert!(!copy.exists() && !build.exists());

    let w = World::new("rename-keep-build");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/make.fail"), "").unwrap();
    let (r, out) = w.run(&["--build"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check build: FAIL (generate: make failed"), "{out}");
    assert!(out.contains("check back: not run"), "{out}");
    assert!(out.contains(&format!("kept {}", w.dir().join("rename-copy").display())), "{out}");
    assert_true_copy(&w);
    assert!(!w.log().contains("--write"), "{}", w.log());
}

// Usage errors and a corpus that is not configured.
#[test]
fn s6_5_usage() {
    let w = World::new("rename-usage");
    let run = |args: &[&str]| {
        let a: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        rename::run(&w.f.path("repo"), &a, &w.env(), &mut Vec::new())
    };
    for bad in [
        &["tiny", "--to", "h"][..],
        &["tiny", "--from", "lib::f"],
        &["tiny", "--from", "lib/f", "--to", "h"],
        &["tiny", "--from", "lib::f", "--to", "a::h"],
        &["tiny", "--from", "lib::f", "--to", "h", "--expect", "fine"],
        &["tiny", "--from", "lib::f", "--to", "h", "-j", "0"],
        &["tiny", "--from", "lib::f", "--to", "h", "--accept", "--accept"],
        &["tiny", "--from", "lib::f", "--to", "h", "--write"],
        &["--from", "lib::f", "--to", "h"],
    ] {
        assert!(matches!(run(bad), Err(Failure::Usage(_))), "{bad:?}");
    }
    std::fs::remove_file(w.dir().join("generate.stamp")).unwrap();
    let r = run(&["tiny", "--from", "lib::f", "--to", "h", "--slip", "/nonexistent"]);
    assert!(matches!(&r, Err(Failure::Error(e)) if e.contains("is not configured")), "{r:?}");
    // `--owned` outside the source directory is an error before slip runs.
    let w = World::new("rename-owned");
    w.records(&Run1::of(State::Verified));
    let outside = w.f.path("repo").display().to_string();
    let (r, _) = w.run(&["--owned", &outside]);
    assert!(
        matches!(&r, Err(Failure::Error(e)) if e.contains("not under the corpus's source directory")),
        "{r:?}"
    );
    assert!(w.log().is_empty());
}

// The copy is a true copy, and the comparison finds every kind of
// difference.
#[test]
fn copy_and_compare() {
    let w = World::new("rename-copy");
    let to = w.f.path("copy");
    let (files, bytes) = rename::copy_tree(&w.src, &to, Some(".git")).unwrap();
    assert_eq!(files, 4);
    assert_eq!(bytes, rename::tree_size(&w.src, Some(".git")).unwrap());
    assert!(rename::copy_tree(&w.src, &to, None).unwrap_err().contains("exists already"));
    let (n, lines) = rename::tree_differences(&w.src, &to, Some(".git"), 20).unwrap();
    assert_eq!((n, lines.len()), (0, 0));
    let t = std::fs::metadata(w.src.join("a.cpp")).unwrap().modified().unwrap();
    assert_eq!(std::fs::metadata(to.join("a.cpp")).unwrap().modified().unwrap(), t);
    std::fs::write(to.join("a.cpp"), POST).unwrap();
    std::fs::remove_file(to.join("b.cpp")).unwrap();
    std::fs::write(to.join("new.cpp"), "").unwrap();
    std::fs::remove_file(to.join("link.h")).unwrap();
    std::os::unix::fs::symlink("a.cpp", to.join("link.h")).unwrap();
    std::fs::remove_file(to.join("sub/c.h")).unwrap();
    std::fs::create_dir(to.join("sub/c.h")).unwrap();
    let (n, lines) = rename::tree_differences(&w.src, &to, Some(".git"), 3).unwrap();
    assert_eq!(n, 5);
    assert_eq!(
        lines,
        ["a.cpp: other bytes", "b.cpp: only in the source", "link.h: a link to another target"]
    );
    let (_, all) = rename::tree_differences(&w.src, &to, Some(".git"), 20).unwrap();
    assert_eq!(all[3..], ["new.cpp: only in the copy", "sub/c.h: of another kind in the copy"]);
}

// The count of `not_plain` refusals at a macro invocation, which demo-2's
// record reads from the result file.
#[test]
fn s6_5_not_plain_at_macro() {
    let mut set = edit_set(d(1), Vec::new());
    let refusal = |reason, macro_site| Refusal {
        cause: Cause::SiteRefused,
        file: Some(0),
        lo: 1,
        hi: 2,
        reason,
        subject: None,
        display: None,
        macro_site,
        other: None,
        observers: 3,
        first: Vec::new(),
    };
    let site = || Some(MacroSite { name_start: 0, name: b"M".to_vec() });
    set.refusals.extend([
        refusal(Reason::NotPlain, site()),
        refusal(Reason::NotPlain, None),
        refusal(Reason::MacroBody, site()),
        refusal(Reason::NotPlain, site()),
    ]);
    assert_eq!(rename::not_plain_at_macro(&set), 2);
}

// Check 2 (`state`): a state that permits a patch, but `slip` wrote none (its
// `--patch` refused at apply), fails.
#[test]
fn s6_5_verified_without_a_patch() {
    let w = World::new("rename-no-patch");
    w.records(&Run1::of(State::Verified));
    std::fs::remove_file(w.f.path("fake/patch")).unwrap();
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert_eq!(
        checks(&out)[1],
        "check state: FAIL (state verified, but slip wrote no patch: its lines say why)"
    );
}

// WP-171 item 1: a compiler crash (status != 0/1, signal, or crash text on
// stderr) is never a rejection, even when both images fail the same way.
#[test]
fn s6_5_accept_crash_is_not_rejection() {
    // Exit 139 on both images: FAILS, naming the command.
    let w = World::new("rename-accept-crash-both");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/crash"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: FAIL"), "{out}");
    let bad = w.src.join("bad.cpp").display().to_string();
    assert!(out.contains(&format!("  {bad}: pre-image exit 139, post-image exit 139")), "{out}");

    // Exit 139 on pre-image and exit 1 on post-image: FAILS, naming the command.
    let w = World::new("rename-accept-crash-pre-reject-post");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/crash.before"), "bad.cpp\n").unwrap();
    std::fs::write(w.f.path("fake/reject.after"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: FAIL"), "{out}");
    let bad = w.src.join("bad.cpp").display().to_string();
    assert!(out.contains(&format!("  {bad}: pre-image exit 139, post-image exit 1")), "{out}");

    // Exit 1 on pre-image and exit 139 on post-image: FAILS, naming the command.
    let w = World::new("rename-accept-reject-pre-crash-post");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/reject"), "bad.cpp\n").unwrap();
    std::fs::write(w.f.path("fake/crash.after"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: FAIL"), "{out}");
    let bad = w.src.join("bad.cpp").display().to_string();
    assert!(out.contains(&format!("  {bad}: pre-image exit 1, post-image exit 139")), "{out}");

    // Exit 1 on both images with crash text ("PLEASE submit a bug report"): FAILS.
    let w = World::new("rename-accept-crash-text");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/crash.text"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: FAIL"), "{out}");
    let bad = w.src.join("bad.cpp").display().to_string();
    assert!(
        out.contains(&format!(
            "  {bad}: pre-image crashed (exit 1), post-image crashed (exit 1): PLEASE submit a bug report"
        )),
        "{out}"
    );

    // Exit 1 on both images with "frontend command failed due to signal": FAILS.
    let w = World::new("rename-accept-crash-signal-text");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/crash.signal_text"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: FAIL"), "{out}");
    let bad = w.src.join("bad.cpp").display().to_string();
    assert!(
        out.contains(&format!(
            "  {bad}: pre-image crashed (exit 1), post-image crashed (exit 1): clang: error: clang frontend command failed due to signal"
        )),
        "{out}"
    );

    // Killed by signal on both images: FAILS.
    let w = World::new("rename-accept-crash-signal");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/crash.signal"), "bad.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: FAIL"), "{out}");
    let bad = w.src.join("bad.cpp").display().to_string();
    assert!(out.contains(&format!("  {bad}: pre-image killed, post-image killed")), "{out}");
}

// WP-171 item 5: `rename/accept-tmp` is removed after `--accept`, both when
// the check passes and when it fails (post-image rejection, crash, or spawn error).
#[test]
fn s6_5_accept_removes_accept_tmp() {
    let w = World::new("rename-accept-tmp-pass");
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&["--accept", "-j", "2"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    assert!(!w.dir().join("rename/accept-tmp").exists(), "accept-tmp leaked on pass");

    let w = World::new("rename-accept-tmp-fail");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/reject.after"), "b.cpp\n").unwrap();
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(!w.dir().join("rename/accept-tmp").exists(), "accept-tmp leaked on reject fail");

    let w = World::new("rename-accept-tmp-spawn-err");
    w.records(&Run1::of(State::Verified));
    let broken = w.f.path("bin/fakecxx");
    common::write_executable(&broken, "#!/nonexistent/wp171-interpreter\n").unwrap();
    let probe_err = std::process::Command::new(&broken).status().unwrap_err();
    assert_eq!(probe_err.kind(), std::io::ErrorKind::NotFound, "{probe_err}");
    let (r, out) = w.run(&["--accept", "-j", "1"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    // The judge cannot be started: its identity probe (the first spawn of
    // it, fix round 1) fails, before any unit runs.
    assert!(out.contains("check accept: FAIL (accept: `clang++-19` oracle ("), "{out}");
    assert!(out.contains("failed to run: No such file or directory"), "{out}");
    assert!(!w.dir().join("rename/accept-tmp").exists(), "accept-tmp leaked on spawn error");
}

/// Whether any logged stand-in command line starts with `cmd`.
fn has_call(log: &str, cmd: &str) -> bool {
    log.lines().any(|l| l.starts_with(cmd))
}

// §6.5 / §9.5 (WP-166): census pre-flight check on every run that needs
// `verified` / `verified_with_residue` (including default with no `--expect`,
// `--expect verified`, `--expect verified_with_residue`, and `--accept`),
// bypassed by `--skip-census` (printed up front, recorded in result.json,
// appended to final line including on FAILED), census errors surfaced rather
// than treated as clean, and skipped on `--expect refused` / `not_verified` /
// `incomplete`.
#[test]
fn s6_5_census_gate() {
    // 1. `--expect verified` refused before rename's map phase on unclean census.
    let w = World::new("rename-census-verified");
    w.records(&Run1::of(State::Verified));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "verified"]);
    assert_eq!(r, Ok(false), "{out}");
    assert!(
        out.contains("census: 2 indeterminate keys in 1 of 3 observers, 1 causes; 0 not ok"),
        "{out}"
    );
    assert!(out.contains("cargo xtask census tiny"), "{out}");
    assert!(!has_call(&w.log(), "rename "), "rename must not start: {}", w.log());

    // 2. `--expect verified_with_residue` refused on unclean census.
    let w = World::new("rename-census-residue");
    w.records(&Run1::of(State::VerifiedWithResidue));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "verified_with_residue"]);
    assert_eq!(r, Ok(false), "{out}");
    assert!(out.contains("cargo xtask census tiny"), "{out}");
    assert!(!has_call(&w.log(), "rename "), "rename must not start: {}", w.log());

    // 3. Default (no `--expect`, no `--accept`) still requires verified /
    //    verified_with_residue and is refused on unclean census.
    let w = World::new("rename-census-default");
    w.records(&Run1::of(State::Verified));
    w.seed_census(2);
    let (r, out) = w.run(&[]);
    assert_eq!(r, Ok(false), "{out}");
    assert!(out.contains("cargo xtask census tiny"), "{out}");
    assert!(!has_call(&w.log(), "rename "), "rename must not start: {}", w.log());

    // 4. `--accept` (without `--expect`) also refused on unclean census.
    let w = World::new("rename-census-accept");
    w.records(&Run1::of(State::Verified));
    w.seed_census(2);
    let (r, out) = w.run(&["--accept"]);
    assert_eq!(r, Ok(false), "{out}");
    assert!(out.contains("cargo xtask census tiny"), "{out}");
    assert!(!has_call(&w.log(), "rename "), "rename must not start: {}", w.log());

    // 5. `--skip-census` prints `census: skipped (--skip-census)` up front,
    //    records `options.skip_census: true` in result.json, and notes it on
    //    the final `ok` line.
    let w = World::new("rename-census-skip");
    w.records(&Run1::of(State::Verified));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "verified", "--skip-census"]);
    assert_eq!(r, Ok(true), "{out}");
    assert!(
        at(&out, "census: skipped (--skip-census)") < at(&out, "step rename: started"),
        "{out}"
    );
    assert!(out.ends_with("corpus rename: ok (census skipped)\n"), "{out}");
    assert_eq!(
        w.result_file().get("options").unwrap().get("skip_census"),
        Some(&Value::Bool(true))
    );
    assert!(!has_call(&w.log(), "parse "), "census must not run: {}", w.log());
    assert!(has_call(&w.log(), "rename "), "rename must run: {}", w.log());

    // 6. `--skip-census` on a failing check still prints the upfront line,
    //    records `skip_census: true` in `.new`, and keeps `(census skipped)`
    //    on the final `FAILED` line.
    let w = World::new("rename-census-skip-fail");
    w.records(&Run1::of(State::Refused));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "verified", "--skip-census"]);
    assert_eq!(r, Ok(false), "{out}");
    assert!(
        at(&out, "census: skipped (--skip-census)") < at(&out, "step rename: started"),
        "{out}"
    );
    assert!(out.ends_with("corpus rename: FAILED (state) (census skipped)\n"), "{out}");
    let new_doc =
        json::parse(&std::fs::read(rename::new_path(&w.f.path(RESULT_FILE))).unwrap()).unwrap();
    assert_eq!(new_doc.get("options").unwrap().get("skip_census"), Some(&Value::Bool(true)));

    // 7. `--skip-census` when `slip rename` errors still prints the upfront line.
    let w = World::new("rename-census-skip-err");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/rename.fail"), "").unwrap();
    let (r, out) = w.run(&["--expect", "verified", "--skip-census"]);
    assert!(matches!(r, Err(Failure::Error(_))), "{r:?}\n{out}");
    assert!(out.contains("census: skipped (--skip-census)\n"), "{out}");

    // 8. A census error inside `corpus rename` is surfaced as a command error
    //    (never treated as clean), rename does not start, and the binary exits 2.
    let w = World::new("rename-census-err");
    w.records(&Run1::of(State::Verified));
    std::fs::write(w.f.path("fake/census.fail"), "").unwrap();
    let (r, out) = w.run(&["--expect", "verified"]);
    assert!(matches!(&r, Err(Failure::Error(e)) if e.contains("census:")), "{r:?}\n{out}");
    assert!(!has_call(&w.log(), "rename "), "rename must not start on census error: {}", w.log());
    let bin_err = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([
            "corpus",
            "rename",
            "tiny",
            "--from",
            "lib::f",
            "--to",
            "h",
            "--expect",
            "verified",
            "--slip",
            w.f.path("bin/slip").to_str().unwrap(),
        ])
        .env("CARGO_MANIFEST_DIR", w.f.path("repo/xtask"))
        .env("SLIP_CORPUS_DIR", w.f.path("corpora"))
        .output()
        .unwrap();
    assert_eq!(
        bin_err.status.code(),
        Some(2),
        "census error inside corpus rename must exit 2; stderr={}",
        String::from_utf8_lossy(&bin_err.stderr)
    );
    assert!(
        String::from_utf8_lossy(&bin_err.stderr).contains("xtask corpus rename: census:"),
        "stderr={}",
        String::from_utf8_lossy(&bin_err.stderr)
    );

    // 9. `--expect refused`, `--expect not_verified` (including with
    //    `--accept`), and `--expect incomplete` do not run the census.
    let w = World::new("rename-census-refused");
    w.records(&Run1::of(State::Refused));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "refused"]);
    assert_eq!(r, Ok(true), "{out}");
    assert!(!has_call(&w.log(), "parse "), "refused must not run census: {}", w.log());

    let w = World::new("rename-census-not-verified");
    w.records(&Run1::of(State::NotVerified));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "not_verified"]);
    assert_eq!(r, Ok(true), "{out}");
    assert!(!has_call(&w.log(), "parse "), "not_verified must not run census: {}", w.log());

    let w = World::new("rename-census-accept-not-verified");
    w.records(&Run1::of(State::NotVerified));
    w.seed_census(2);
    let (r, out) = w.run(&["--accept", "--expect", "not_verified"]);
    assert_eq!(r, Ok(true), "{out}");
    assert!(
        !has_call(&w.log(), "parse "),
        "--accept --expect not_verified must not run census: {}",
        w.log()
    );

    let w = World::new("rename-census-incomplete");
    w.records(&Run1::of(State::Incomplete));
    w.seed_census(2);
    let (r, out) = w.run(&["--expect", "incomplete"]);
    assert_eq!(r, Ok(true), "{out}");
    assert!(!has_call(&w.log(), "parse "), "incomplete must not run census: {}", w.log());
}

// The stand-in supplies the plan and map shards. Keep the on-disk database
// in step with that plan so the real preflight and all six checks run.
fn coverage_fixture(
    tag: &str,
    entries: &[(&str, PlanReason)],
    failed: bool,
    expected: &str,
) -> (bool, String, String) {
    let w = World::with_corpora(tag, &format!("{CORPORA}{expected}"));
    let mut plan = w.plan();
    plan.observers.truncate(1);
    let db = w.dir().join("build/compile_commands.json");
    let Value::Array(mut commands) = json::parse(&std::fs::read(&db).unwrap()).unwrap() else {
        panic!()
    };
    commands.truncate(1);
    let mut run = Run1::of(State::Verified);
    if failed {
        run.map_outcomes.push(("a.cpp", Status::Failed, "parse failed"));
    }
    for &(file, reason) in entries {
        std::fs::write(w.src.join(file), "").unwrap();
        run.excluded.push(Excluded {
            configuration: 0,
            entry: commands.len() as u64,
            file: file.as_bytes().to_vec(),
            reason,
            detail: String::new(),
        });
        let args = match reason {
            PlanReason::MalformedEntry => vec![],
            PlanReason::UnsupportedCompiler => vec!["clang-cl", file],
            _ => vec!["clang", file],
        };
        commands.push(Value::Object(vec![
            ("directory".into(), Value::Str(w.src.display().to_string())),
            ("file".into(), Value::Str(file.into())),
            (
                "arguments".into(),
                Value::Array(args.into_iter().map(|s| Value::Str(s.into())).collect()),
            ),
        ]));
    }
    std::fs::write(db, json::write_pretty(&Value::Array(commands)).unwrap()).unwrap();
    w.records_with_plan(&run, plan);
    let (result, out) = w.run(&["--skip-census", "--accept", "--build", "-j", "1"]);
    let ok = result.unwrap_or_else(|err| panic!("{err:?}\n{out}"));
    let path = w.f.path(RESULT_FILE);
    let path = if ok { path } else { rename::new_path(&path) };
    let result = json::parse(&std::fs::read(path).unwrap()).unwrap();
    let coverage = &result.get("checks").unwrap().as_array().unwrap()[0];
    assert_eq!(coverage.get("check").unwrap().as_str(), Some("coverage"));
    let detail = coverage.get("detail").unwrap().as_str().unwrap();
    (ok, out, detail.to_owned())
}

#[test]
fn wp538_assembly_is_listed_and_counted_before_later_checks() {
    let (ok, out, detail) =
        coverage_fixture("rename-assembly", &[("fast.S", PlanReason::NotACompile)], false, "");
    assert!(ok, "{out}");
    assert_eq!(out.matches("  excluded fast.S: not_a_compile\n").count(), 1, "{out}");
    assert!(at(&out, "  excluded fast.S:") < at(&out, "check coverage:"));
    assert_eq!(detail, "1 of 1 observer ok, 1 not_a_compile");
    let lines = checks(&out);
    assert_eq!(lines[0], format!("check coverage: ok ({detail})"));
    assert_eq!(lines.len(), 6);
    assert!(lines[1..].iter().all(|line| line.contains(": ok (")), "{out}");
}

#[test]
fn wp538_assembly_outside_src_is_listed_by_absolute_path_and_counted() {
    let f = Fixture::empty("rename-assembly-outside-src");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let st = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    let o = one_observer(&src, "a.cpp", 1);
    let obj = f.path("build/lib/fast.S");
    let excluded = vec![Excluded {
        configuration: 0,
        entry: 7,
        file: obj.display().to_string().into_bytes(),
        reason: PlanReason::NotACompile,
        detail: "input is not a source file".into(),
    }];
    let plan = st.publish_plan(&hand_plan(vec![o.clone()], excluded).to_bytes()).unwrap();
    let sh = ok_shard(o.id, 0).to_bytes();
    let sid = id(&sh);
    st.publish_shard(&plan, Phase::Map, 1, &o.id, &sh).unwrap();
    let job = Job {
        observer: o.id,
        attempt: 1,
        end: End::Completed,
        shard: Some(sid),
        verify: None,
        queued_ns: 0,
        wall_ns: 1,
        cpu_ns: 1,
        peak_rss: 1,
        estimate: 1,
    };
    let run_path = st
        .publish_run(&plan, Phase::Map, 1, STARTED, &hand_run(plan, vec![job]).to_bytes())
        .unwrap();
    drop(st);
    let loaded = xtask::perf::load(&run_path).unwrap();
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(outcome, rename::Outcome::Ok("1 of 1 observer ok, 1 not_a_compile".into()));
    assert_eq!(lines, [format!("  excluded {}: not_a_compile", obj.display())]);
}

#[test]
fn wp538_source_only_has_a_zero_count_and_no_listing() {
    let (ok, out, detail) = coverage_fixture("rename-source", &[], false, "");
    assert!(ok, "{out}");
    assert_eq!(detail, "1 of 1 observer ok, 0 not_a_compile");
    assert_eq!(checks(&out)[0], format!("check coverage: ok ({detail})"));
    assert!(!out.contains("  excluded "), "{out}");
}

#[test]
fn wp538_other_exclusions_still_stop_coverage() {
    // An unsupported compiler can reject exactly the same assembly file
    // before the normaliser examines the extension.
    for (file, reason, name) in [
        ("solver.f90", PlanReason::UnsupportedLanguage, "unsupported_language"),
        ("fast.S", PlanReason::UnsupportedCompiler, "unsupported_compiler"),
        ("gen.cpp", PlanReason::MissingFile, "missing_file"),
        ("odd.cpp", PlanReason::UnsupportedFlag, "unsupported_flag"),
    ] {
        let (ok, out, detail) = coverage_fixture(name, &[(file, reason)], false, "");
        assert!(!ok, "{out}");
        assert!(out.contains(&format!("  excluded {file}: {name}\n")), "{out}");
        assert_eq!(detail, "1 database entry excluded beyond the expected 0, 0 not_a_compile");
        assert_eq!(checks(&out)[0], format!("check coverage: FAIL ({detail})"));
        assert_eq!(checks(&out)[1], "check state: not run (an earlier check failed)");
    }
}

#[test]
fn wp538_failed_observer_still_stops_coverage_with_assembly() {
    let (ok, out, detail) =
        coverage_fixture("rename-unparsed", &[("fast.S", PlanReason::NotACompile)], true, "");
    assert!(!ok, "{out}");
    assert!(out.contains("  excluded fast.S: not_a_compile\n"), "{out}");
    assert!(out.contains("  a.cpp: failed: parse failed\n"), "{out}");
    assert_eq!(detail, "1 observer not ok beyond the expected 0, 1 not_a_compile");
    assert_eq!(checks(&out)[0], format!("check coverage: FAIL ({detail})"));
    assert_eq!(checks(&out)[1], "check state: not run (an earlier check failed)");
}

#[test]
fn wp538_counts_entries_without_capping_the_listing_or_hiding_failures() {
    // Each command counts even when several name the same file. The
    // diagnostic limit applies only to errors, never to this inventory.
    let mut entries = vec![("shared.bc", PlanReason::NotACompile); 11];
    entries.push(("bad.cpp", PlanReason::MalformedEntry));
    let (ok, out, detail) = coverage_fixture("rename-many", &entries, false, "");
    assert!(!ok, "{out}");
    assert_eq!(out.matches("  excluded shared.bc: not_a_compile\n").count(), 11, "{out}");
    assert!(out.contains("  excluded bad.cpp: malformed_entry\n"), "{out}");
    assert_eq!(detail, "1 database entry excluded beyond the expected 0, 11 not_a_compile");
    assert_eq!(checks(&out)[0], format!("check coverage: FAIL ({detail})"));
}

#[test]
fn wp538_explicit_exclusion_still_requires_its_exact_reason() {
    let entries = [("fast.S", PlanReason::NotACompile)];
    let (ok, out, detail) = coverage_fixture(
        "rename-listed",
        &entries,
        false,
        "expected_excluded = [\"not_a_compile:fast.S:assembly\"]\n",
    );
    assert!(ok, "{out}");
    assert_eq!(out.matches("  excluded fast.S: not_a_compile\n").count(), 1);
    assert_eq!(detail, "1 of 1 observer ok (1 expected excluded), 1 not_a_compile");
    let (ok, out, detail) = coverage_fixture(
        "rename-conflict",
        &entries,
        false,
        "expected_excluded = [\"unsupported_flag:fast.S:unexpected option\"]\n",
    );
    assert!(!ok, "{out}");
    assert_eq!(detail, "expected excluded entry fast.S is not_a_compile, 1 not_a_compile");
    assert!(out.contains("  excluded fast.S: not_a_compile (expected unsupported_flag)"), "{out}");
}

// §6.5 (WP-169 case a): all observers `ok` passes `coverage`, and a corpus
// whose not-ok set exactly equals its `expected_unparsed` list with matching
// outcomes also passes `coverage`.
#[test]
fn s6_5_coverage_ok() {
    let w = World::new("rename-cov-all-ok");
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(c[0], "check coverage: ok (3 of 3 observers ok, 0 not_a_compile)");
    assert!(out.ends_with("corpus rename: ok\n"), "{out}");

    let corpora =
        format!("{CORPORA}expected_unparsed = [\"diagnosed:bad.cpp:intentional syntax error\"]\n");
    let w = World::with_corpora("rename-cov-expected-ok", &corpora);
    let mut run = Run1::of(State::Verified);
    run.map_outcomes = vec![("bad.cpp", Status::Diagnosed, "bad.cpp:1:9: error: expected ')'")];
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(
        c[0],
        "check coverage: ok (2 of 3 observers ok (1 expected unparsed), 0 not_a_compile)"
    );
    assert!(out.ends_with("corpus rename: ok\n"), "{out}");
}

#[test]
fn wp545_rename_allows_only_declared_paths_in_each_tree() {
    if !tools_present() {
        return;
    }
    let corpora = format!(
        r#"{CORPORA}expected_unparsed = ["diagnosed:b.cpp:configuration", "diagnosed:bad.cpp:syntax error"]
"#
    );
    let w = World::with_corpora("rename-allow-paths", &corpora);
    let mut run = Run1::of(State::VerifiedByOutcome);
    run.map_outcomes = vec![
        ("b.cpp", Status::Diagnosed, "b.cpp:1:1: error: missing type"),
        ("bad.cpp", Status::Diagnosed, "bad.cpp:1:9: error: expected ')'"),
    ];
    w.records(&run);
    let (result, out) = w.run(&["--build", "--expect", "verified_by_outcome"]);
    assert!(matches!(result, Ok(true)), "{result:?}\n{out}");
    let log = w.log();
    let calls: Vec<_> = log.lines().filter(|l| l.starts_with("rename ")).collect();
    assert_eq!(calls.len(), 2, "{log}");
    for (call, root) in
        calls.into_iter().zip([w.src.clone(), w.src.parent().unwrap().join("rename-copy")])
    {
        let args: Vec<_> = call.split_whitespace().collect();
        let allowed: Vec<_> = args
            .windows(2)
            .filter(|a| a[0] == "--allow-unparsed")
            .map(|a| PathBuf::from(a[1]))
            .collect();
        assert_eq!(allowed, [root.join("b.cpp"), root.join("bad.cpp")], "{call}");
    }
}

// §6.5 (WP-169 case b): an observer not `ok` beyond the expected list fails
// `coverage`, prints the observer with outcome and first error line, leaves
// later checks `not run`, and exits as a failed check — including when the
// total not-ok count equals the expected count but the observer sets differ.
#[test]
fn s6_5_coverage_unexpected_not_ok() {
    let w = World::new("rename-cov-unexpected");
    let mut run = Run1::of(State::Verified);
    run.map_outcomes = vec![(
        "bad.cpp",
        Status::Diagnosed,
        "bad.cpp:1:9: error: expected ')'\nsecond diagnostic line",
    )];
    w.records(&run);
    let (r, out) = w.run(&["--accept"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("  bad.cpp: diagnosed: bad.cpp:1:9: error: expected ')'\n"), "{out}");
    assert!(!out.contains("second diagnostic line"), "{out}");
    let c = checks(&out);
    assert_eq!(c.len(), 6);
    assert_eq!(
        c[0],
        "check coverage: FAIL (1 observer not ok beyond the expected 0, 0 not_a_compile)"
    );
    for (line, name) in c[1..].iter().zip(["state", "determinism", "accept", "build", "back"]) {
        assert_eq!(*line, format!("check {name}: not run (an earlier check failed)"));
    }
    assert!(out.ends_with("corpus rename: FAILED (coverage)\n"), "{out}");
    assert!(!w.log().contains("reduce"), "{}", w.log());
    assert!(!w.f.path(RESULT_FILE).exists());
    assert!(rename::new_path(&w.f.path(RESULT_FILE)).is_file());

    // Equal count, different set: `bad.cpp` is expected diagnosed but parsed ok,
    // while `a.cpp` failed with diagnosed (1 not-ok == 1 expected, different set).
    let corpora =
        format!("{CORPORA}expected_unparsed = [\"diagnosed:bad.cpp:intentional syntax error\"]\n");
    let w = World::with_corpora("rename-cov-set-not-count", &corpora);
    let mut run = Run1::of(State::Verified);
    run.map_outcomes = vec![("a.cpp", Status::Diagnosed, "a.cpp:1:1: error: boom")];
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(
        c[0],
        "check coverage: FAIL (1 observer not ok beyond the expected 1, 0 not_a_compile)"
    );
    assert!(out.contains("  a.cpp: diagnosed: a.cpp:1:1: error: boom\n"), "{out}");
    assert!(out.contains("  bad.cpp: ok (expected diagnosed)\n"), "{out}");
    assert_eq!(c[1], "check state: not run (an earlier check failed)");
    assert!(out.ends_with("corpus rename: FAILED (coverage)\n"), "{out}");
}

// §6.5 (WP-169 case c): a listed expected-unparsed observer that parsed (`ok`)
// or ended with another outcome (`failed` instead of `diagnosed`) fails
// `coverage`, stops later checks, and writes no absolute path to result JSON.
#[test]
fn s6_5_coverage_expected_parsed_or_changed() {
    let corpora =
        format!("{CORPORA}expected_unparsed = [\"diagnosed:bad.cpp:intentional syntax error\"]\n");
    let w = World::with_corpora("rename-cov-expected-parsed", &corpora);
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(
        c[0],
        "check coverage: FAIL (expected unparsed observer bad.cpp is ok, 0 not_a_compile)"
    );
    assert!(out.contains("  bad.cpp: ok (expected diagnosed)\n"), "{out}");
    for (line, name) in c[1..].iter().zip(["state", "determinism", "accept", "build", "back"]) {
        assert_eq!(*line, format!("check {name}: not run (an earlier check failed)"));
    }
    assert!(out.ends_with("corpus rename: FAILED (coverage)\n"), "{out}");

    // Same path, different non-ok outcome (`failed` instead of `diagnosed`).
    let w = World::with_corpora("rename-cov-expected-changed", &corpora);
    let mut run = Run1::of(State::Verified);
    run.map_outcomes = vec![("bad.cpp", Status::Failed, "worker exited 139")];
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(
        c[0],
        "check coverage: FAIL (expected unparsed observer bad.cpp is failed, 0 not_a_compile)"
    );
    assert!(out.contains("  bad.cpp: failed (expected diagnosed): worker exited 139\n"), "{out}");
    assert_eq!(c[1], "check state: not run (an earlier check failed)");
    assert!(out.ends_with("corpus rename: FAILED (coverage)\n"), "{out}");
}

// §6.5 (WP-169 item 2): `coverage` prints at most 10 unexpected observers.
#[test]
fn s6_5_coverage_lists_at_most_ten() {
    let f = Fixture::empty("rename-cov-cap10");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let store = f.path("store");
    let st = Store::open(&store, Access::Exclusive).unwrap();
    let observers: Vec<Observer> = (0..12u8)
        .map(|i| {
            let main = src.join(format!("u{i:02}.cpp")).display().to_string().into_bytes();
            let command = Cmd {
                directory: src.display().to_string().into_bytes(),
                argv: vec![b"clang++".to_vec(), main.clone()],
                env: vec![],
            };
            Observer {
                id: command.observer_id(),
                command,
                language: Language::Cxx,
                main: FileRef { path: main, size: 1, content: d(i) },
                cost_hint: 100 - u64::from(i),
                origins: vec![Origin { configuration: 0, entry: u64::from(i) }],
            }
        })
        .collect();
    let plan_obj = Plan {
        closed_world: false,
        tool_slip: "0.0.0".into(),
        tool_kiln: "1.3.0".into(),
        configurations: vec![Configuration {
            name: "default".into(),
            database: FileRef { path: b"/db".to_vec(), size: 2, content: d(9) },
        }],
        observers: observers.clone(),
        excluded: vec![],
    };
    let plan = st.publish_plan(&plan_obj.to_bytes()).unwrap();
    let mut jobs = Vec::new();
    for (i, o) in observers.iter().enumerate() {
        let sh = Shard {
            observer: o.id,
            phase: Phase::Map,
            round: 1,
            outcome: ShardOutcome {
                status: Status::Failed,
                errors: 1,
                warnings: 0,
                message: format!("cannot enter /missing/{i:02}: No such file or directory"),
            },
            inputs: None,
            counters: Vec::new(),
            digests: None,
            verdict: None,
            edits: None,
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
            coverage: None,
        };
        let bytes = sh.to_bytes();
        let sid = id(&bytes);
        st.publish_shard(&plan, Phase::Map, 1, &o.id, &bytes).unwrap();
        jobs.push(Job {
            observer: o.id,
            attempt: 1,
            end: End::Completed,
            shard: Some(sid),
            verify: None,
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: 1,
            estimate: 1,
        });
    }
    let rec = RunRecord {
        run: Run {
            tool_slip: "0.0.0".into(),
            tool_kiln: "1.3.0".into(),
            plan,
            phase: Phase::Map,
            round: 1,
            started_unix_ns: STARTED,
            wall_ns: 1,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 1,
        },
        jobs,
    };
    let run_path = st.publish_run(&plan, Phase::Map, 1, STARTED, &rec.to_bytes()).unwrap();
    drop(st);
    let loaded = xtask::perf::load(&run_path).unwrap();
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail("12 observers not ok beyond the expected 0, 0 not_a_compile".into())
    );
    assert_eq!(lines.len(), 11);
    assert!(lines[0].contains("u00.cpp: failed: cannot enter /missing/00"), "{}", lines[0]);
    assert_eq!(lines[10], "  (+2 more)");
}

// §6.5 (WP-169 case d): before `slip` runs, every compilation database entry's
// `directory` must exist and be a directory, and its `file` (relative or
// absolute) must exist; otherwise stop with exit status 2 before `slip` runs,
// naming the count and the first 10, with no store written.
#[test]
fn s6_5_preflight_database_entries() {
    let w = World::new("rename-db-missing-dir");
    let missing_dir = w.dir().join("no-such-build-dir");
    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(missing_dir.display().to_string())),
        ("file".to_owned(), Value::Str(w.src.join("a.cpp").display().to_string())),
        ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
    ])]);
    std::fs::write(w.dir().join("build/compile_commands.json"), json::write_pretty(&db).unwrap())
        .unwrap();
    let (r, _) = w.run(&[]);
    let Err(Failure::Error(msg)) = r else { panic!("expected Failure::Error, got {r:?}") };
    assert!(
        msg.starts_with(&format!("1 database entry cannot run: {}:", missing_dir.display())),
        "{msg}"
    );
    assert!(w.log().is_empty(), "slip must not run: {}", w.log());
    assert!(!w.store().exists(), "no store may be written");
    assert!(!w.dir().join("rename").exists(), "no rename/ dir may be written");

    // Verify the `xtask` CLI exits with status 2 (not 1) and writes no store.
    let cli = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(w.f.path("repo"))
        .args([
            "corpus",
            "rename",
            "tiny",
            "--from",
            "lib::f",
            "--to",
            "h",
            "--slip",
            &w.f.path("bin/slip").display().to_string(),
        ])
        .env("CARGO_MANIFEST_DIR", w.f.path("repo/xtask"))
        .env("SLIP_CORPUS_DIR", w.f.path("corpora"))
        .output()
        .unwrap();
    assert_eq!(cli.status.code(), Some(2), "stderr: {}", String::from_utf8_lossy(&cli.stderr));
    let stderr = String::from_utf8_lossy(&cli.stderr);
    assert!(
        stderr.contains(&format!(
            "corpus rename: 1 database entry cannot run: {}:",
            missing_dir.display()
        )),
        "{stderr}"
    );
    assert!(w.log().is_empty(), "slip must not run: {}", w.log());
    assert!(!w.store().exists(), "no store may be written");

    // Directory is a regular file, missing relative file, missing absolute file,
    // and >10 broken entries (capped at first 10).
    let w = World::new("rename-db-various");
    let not_a_dir = w.src.join("a.cpp");
    let missing_abs = w.src.join("missing_abs.cpp");
    let mut entries = vec![
        Value::Object(vec![
            ("directory".to_owned(), Value::Str(not_a_dir.display().to_string())),
            ("file".to_owned(), Value::Str("a.cpp".to_owned())),
            ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
        ]),
        Value::Object(vec![
            ("directory".to_owned(), Value::Str(w.src.display().to_string())),
            ("file".to_owned(), Value::Str("sub/missing_rel.cpp".to_owned())),
            ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
        ]),
        Value::Object(vec![
            ("directory".to_owned(), Value::Str(w.src.display().to_string())),
            ("file".to_owned(), Value::Str(missing_abs.display().to_string())),
            ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
        ]),
    ];
    for i in 0..9 {
        entries.push(Value::Object(vec![
            (
                "directory".to_owned(),
                Value::Str(w.dir().join(format!("missing_{i:02}")).display().to_string()),
            ),
            ("file".to_owned(), Value::Str("x.cpp".to_owned())),
            ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
        ]));
    }
    let db = Value::Array(entries);
    std::fs::write(w.dir().join("build/compile_commands.json"), json::write_pretty(&db).unwrap())
        .unwrap();
    let (r, _) = w.run(&[]);
    let Err(Failure::Error(msg)) = r else { panic!("expected Failure::Error, got {r:?}") };
    assert!(msg.starts_with("12 database entries cannot run:"), "{msg}");
    assert!(msg.contains("not a directory"), "{msg}");
    assert!(msg.contains("sub/missing_rel.cpp"), "{msg}");
    assert!(msg.contains("missing_abs.cpp"), "{msg}");
    assert_eq!(msg.lines().count(), 10, "{msg}");
    assert!(msg.contains("missing_06"), "{msg}");
    assert!(!msg.contains("missing_07"), "{msg}");
    assert!(w.log().is_empty());
    assert!(!w.store().exists());
}

// §6.5 (WP-169 + WP-166 ordering): `check_database` MUST run before
// `check_census`. With BOTH a broken database AND a census that would fail
// (unclean census or failing stand-in `slip parse`), the database error wins
// with exit status 2 (`Failure::Error`), zero `slip` calls (`plan`/`parse`
// never invoked), and no store written.
#[test]
fn s6_5_preflight_database_before_census() {
    // Subcase 1: broken database + unclean census -> database error wins (exit 2),
    // zero census calls, no census store written.
    let w = World::new("rename-db-before-unclean");
    w.seed_census(2);
    let missing_dir = w.dir().join("missing-build-dir-1");
    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(missing_dir.display().to_string())),
        ("file".to_owned(), Value::Str(w.src.join("a.cpp").display().to_string())),
        ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
    ])]);
    std::fs::write(w.dir().join("build/compile_commands.json"), json::write_pretty(&db).unwrap())
        .unwrap();
    let (r, out) = w.run(&["--expect", "verified"]);
    let Err(Failure::Error(msg)) = r else {
        panic!("expected database Failure::Error before unclean census, got {r:?}\n{out}");
    };
    assert!(
        msg.starts_with(&format!("1 database entry cannot run: {}:", missing_dir.display())),
        "{msg}"
    );
    assert!(!out.contains("census:"), "census must not run: {out}");
    assert!(w.log().is_empty(), "zero slip calls expected before database check: {}", w.log());
    assert!(!w.dir().join("stores/census").exists(), "no census store may be written");
    assert!(!w.store().exists(), "no rename store may be written");

    let cli = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(w.f.path("repo"))
        .args([
            "corpus",
            "rename",
            "tiny",
            "--from",
            "lib::f",
            "--to",
            "h",
            "--expect",
            "verified",
            "--slip",
            &w.f.path("bin/slip").display().to_string(),
        ])
        .env("CARGO_MANIFEST_DIR", w.f.path("repo/xtask"))
        .env("SLIP_CORPUS_DIR", w.f.path("corpora"))
        .output()
        .unwrap();
    assert_eq!(cli.status.code(), Some(2), "stderr: {}", String::from_utf8_lossy(&cli.stderr));
    let stderr = String::from_utf8_lossy(&cli.stderr);
    assert!(stderr.contains("1 database entry cannot run:"), "{stderr}");
    assert!(!stderr.contains("census:"), "{stderr}");
    assert!(
        !String::from_utf8_lossy(&cli.stdout).contains("census:"),
        "stdout: {}",
        String::from_utf8_lossy(&cli.stdout)
    );
    assert!(w.log().is_empty(), "zero slip calls expected: {}", w.log());

    // Subcase 2: broken database + failing census stand-in (`fake/census.fail`) ->
    // database error wins (exit 2), NOT census error, with zero `slip` calls.
    let w = World::new("rename-db-before-failing");
    w.seed_census(0);
    std::fs::write(w.f.path("fake/census.fail"), "").unwrap();
    let missing_dir = w.dir().join("missing-build-dir-2");
    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(missing_dir.display().to_string())),
        ("file".to_owned(), Value::Str(w.src.join("a.cpp").display().to_string())),
        ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
    ])]);
    std::fs::write(w.dir().join("build/compile_commands.json"), json::write_pretty(&db).unwrap())
        .unwrap();
    let (r, out) = w.run(&["--expect", "verified"]);
    let Err(Failure::Error(msg)) = r else {
        panic!("expected database Failure::Error before failing census, got {r:?}\n{out}");
    };
    assert!(
        msg.starts_with(&format!("1 database entry cannot run: {}:", missing_dir.display())),
        "{msg}"
    );
    assert!(!msg.contains("census:"), "database error must win over census error: {msg}");
    assert!(w.log().is_empty(), "zero slip calls expected: {}", w.log());
    assert!(!w.dir().join("stores/census").exists(), "no census store may be written");
    assert!(!w.store().exists(), "no rename store may be written");

    let cli = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(w.f.path("repo"))
        .args([
            "corpus",
            "rename",
            "tiny",
            "--from",
            "lib::f",
            "--to",
            "h",
            "--expect",
            "verified",
            "--slip",
            &w.f.path("bin/slip").display().to_string(),
        ])
        .env("CARGO_MANIFEST_DIR", w.f.path("repo/xtask"))
        .env("SLIP_CORPUS_DIR", w.f.path("corpora"))
        .output()
        .unwrap();
    assert_eq!(cli.status.code(), Some(2), "stderr: {}", String::from_utf8_lossy(&cli.stderr));
    let stderr = String::from_utf8_lossy(&cli.stderr);
    assert!(stderr.contains("1 database entry cannot run:"), "{stderr}");
    assert!(!stderr.contains("census:"), "{stderr}");
    assert!(w.log().is_empty(), "zero slip calls expected: {}", w.log());
}

// Helper for hand-built store unit tests of `check_coverage`.
fn one_observer(src: &Path, name: &str, salt: u8) -> Observer {
    let main = src.join(name).display().to_string().into_bytes();
    let command = Cmd {
        directory: src.display().to_string().into_bytes(),
        argv: vec![b"clang++".to_vec(), main.clone()],
        env: vec![],
    };
    Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef { path: main, size: 1, content: d(salt) },
        cost_hint: 10,
        origins: vec![Origin { configuration: 0, entry: u64::from(salt) }],
    }
}

fn ok_shard(observer: Digest, warnings: u64) -> Shard {
    Shard {
        observer,
        phase: Phase::Map,
        round: 1,
        outcome: ShardOutcome { status: Status::Ok, errors: 0, warnings, message: String::new() },
        inputs: Some(Vec::new()),
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: None,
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
        coverage: None,
    }
}

fn hand_plan(observers: Vec<Observer>, excluded: Vec<Excluded>) -> Plan {
    Plan {
        closed_world: false,
        tool_slip: "0.0.0".into(),
        tool_kiln: "1.3.0".into(),
        configurations: vec![Configuration {
            name: "default".into(),
            database: FileRef { path: b"/db".to_vec(), size: 2, content: d(9) },
        }],
        observers,
        excluded,
    }
}

fn hand_run(plan: Digest, jobs: Vec<Job>) -> RunRecord {
    RunRecord {
        run: Run {
            tool_slip: "0.0.0".into(),
            tool_kiln: "1.3.0".into(),
            plan,
            phase: Phase::Map,
            round: 1,
            started_unix_ns: STARTED,
            wall_ns: 1,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 1,
        },
        jobs,
    }
}

// §6.5 (WP-169 fix round 1, item 1): `coverage` enforces `plan.excluded`
// against `expected_excluded` (exact set and reason match), caps printed lines
// at 10 with `  (+n more)`, and gives excluded failures precedence over
// observer failures.
#[test]
fn s6_5_coverage_excluded() {
    // 1. Non-empty `plan.excluded` with empty `expected_excluded` fails `coverage`.
    let w = World::new("rename-cov-excl-fail");
    let mut run = Run1::of(State::Verified);
    run.excluded = vec![Excluded {
        configuration: 0,
        entry: 3,
        file: w.src.join("extra.cpp").display().to_string().into_bytes(),
        reason: PlanReason::UnsupportedFlag,
        detail: "-fweird".into(),
    }];
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(
        c[0],
        "check coverage: FAIL (1 database entry excluded beyond the expected 0, 0 not_a_compile)"
    );
    assert!(out.contains("  excluded extra.cpp: unsupported_flag: -fweird\n"), "{out}");
    assert_eq!(c[1], "check state: not run (an earlier check failed)");

    // 2. Matching `expected_excluded` passes `coverage` (both alone and with `expected_unparsed`).
    let corpora = format!(
        "{CORPORA}expected_excluded = [\"unsupported_flag:extra.cpp:uses -fweird\"]\n\
         expected_unparsed = [\"diagnosed:bad.cpp:intentional syntax error\"]\n"
    );
    let w = World::with_corpora("rename-cov-excl-ok", &corpora);
    let mut run = Run1::of(State::Verified);
    run.map_outcomes = vec![("bad.cpp", Status::Diagnosed, "bad.cpp:1:9: error: expected ')'")];
    run.excluded = vec![Excluded {
        configuration: 0,
        entry: 3,
        file: w.src.join("extra.cpp").display().to_string().into_bytes(),
        reason: PlanReason::UnsupportedFlag,
        detail: "-fweird".into(),
    }];
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    assert_eq!(
        checks(&out)[0],
        "check coverage: ok (2 of 3 observers ok (1 expected unparsed, 1 expected excluded), 0 not_a_compile)"
    );

    // 3. Listed `expected_excluded` entry that was NOT excluded fails `coverage`.
    let corpora =
        format!("{CORPORA}expected_excluded = [\"unsupported_flag:extra.cpp:uses -fweird\"]\n");
    let w = World::with_corpora("rename-cov-excl-missing", &corpora);
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert_eq!(
        checks(&out)[0],
        "check coverage: FAIL (expected excluded entry extra.cpp is not excluded, 0 not_a_compile)"
    );
    assert!(
        out.contains("  excluded extra.cpp: not excluded (expected unsupported_flag)\n"),
        "{out}"
    );

    // 4. Listed `expected_excluded` entry excluded with a different reason fails `coverage`.
    let w = World::with_corpora("rename-cov-excl-wrong-reason", &corpora);
    let mut run = Run1::of(State::Verified);
    run.excluded = vec![Excluded {
        configuration: 0,
        entry: 3,
        file: b"extra.cpp".to_vec(),
        reason: PlanReason::MalformedEntry,
        detail: "missing arguments".into(),
    }];
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert_eq!(
        checks(&out)[0],
        "check coverage: FAIL (expected excluded entry extra.cpp is malformed_entry, 0 not_a_compile)"
    );
    assert!(
        out.contains(
            "  excluded extra.cpp: malformed_entry (expected unsupported_flag): missing arguments\n"
        ),
        "{out}"
    );

    // 5. >10 unexpected excluded entries capped at 10 with `  (+2 more)`, and
    // precedence when both excluded and unparsed fail.
    let f = Fixture::empty("rename-cov-excl-cap10");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let st = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    let o = one_observer(&src, "a.cpp", 1);
    let excluded: Vec<Excluded> = (0..12u64)
        .map(|i| Excluded {
            configuration: 0,
            entry: i + 10,
            file: src.join(format!("e{i:02}.cpp")).display().to_string().into_bytes(),
            reason: PlanReason::UnsupportedFlag,
            detail: format!("-fbad-{i:02}"),
        })
        .collect();
    let plan = st.publish_plan(&hand_plan(vec![o.clone()], excluded).to_bytes()).unwrap();
    // Leave `a.cpp` with no job as well to test precedence (excluded wins detail).
    let run_path =
        st.publish_run(&plan, Phase::Map, 1, STARTED, &hand_run(plan, vec![]).to_bytes()).unwrap();
    drop(st);
    let loaded = xtask::perf::load(&run_path).unwrap();
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail(
            "12 database entries excluded beyond the expected 0, 0 not_a_compile".into()
        )
    );
    // 10 entries listed + trailing `(+3 more)` (12 excluded + 1 observer no-job = 13 total).
    assert_eq!(lines.len(), 11, "{lines:?}");
    assert_eq!(lines[0], "  excluded e00.cpp: unsupported_flag: -fbad-00");
    assert_eq!(lines[9], "  excluded e09.cpp: unsupported_flag: -fbad-09");
    assert_eq!(lines[10], "  (+3 more)");

    // Also test >10 missing `expected_excluded` entries (both `detail` and `lines` `(+n more)`).
    let f = Fixture::empty("rename-cov-excl-missing-cap10");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let st = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    let o = one_observer(&src, "a.cpp", 1);
    let plan = st.publish_plan(&hand_plan(vec![o.clone()], vec![]).to_bytes()).unwrap();
    let sh_bytes = ok_shard(o.id, 0).to_bytes();
    let sid = id(&sh_bytes);
    st.publish_shard(&plan, Phase::Map, 1, &o.id, &sh_bytes).unwrap();
    let job = Job {
        observer: o.id,
        attempt: 1,
        end: End::Completed,
        shard: Some(sid),
        verify: None,
        queued_ns: 0,
        wall_ns: 1,
        cpu_ns: 1,
        peak_rss: 1,
        estimate: 1,
    };
    let run_path = st
        .publish_run(&plan, Phase::Map, 1, STARTED, &hand_run(plan, vec![job]).to_bytes())
        .unwrap();
    drop(st);
    let loaded = xtask::perf::load(&run_path).unwrap();
    let expected: Vec<ExpectedExcluded> = (0..12)
        .map(|i| ExpectedExcluded {
            path: format!("m{i:02}.cpp"),
            reason: PlanReason::NotACompile,
            note: "link step".into(),
        })
        .collect();
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &expected);
    assert_eq!(
        outcome,
        rename::Outcome::Fail(
            "expected excluded entry m00.cpp is not excluded (+11 more), 0 not_a_compile".into()
        )
    );
    assert_eq!(lines.len(), 11, "{lines:?}");
    assert_eq!(lines[0], "  excluded m00.cpp: not excluded (expected not_a_compile)");
    assert_eq!(lines[10], "  (+2 more)");
}

// §6.5 (WP-169 fix round 1, item 2): hand-built store cases covering every
// `check_coverage` failure path: (a) observer with no job, (b) missing shard,
// (c) shard from another run, (d) job with no shard, (e) no map run record,
// and (f) listed expected path absent from plan / not excluded; plus singular
// `1 of 1 observer ok`.
#[test]
fn s6_5_coverage_store_failure_paths() {
    // Baseline: 1 observer ok uses singular `1 of 1 observer ok`.
    let f = Fixture::empty("rename-cov-paths");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let o = one_observer(&src, "a.cpp", 1);
    let make_store = |sub: &str, jobs: Vec<Job>, shard: Option<&[u8]>| {
        let st = Store::open(&f.path(sub), Access::Exclusive).unwrap();
        let plan = st.publish_plan(&hand_plan(vec![o.clone()], vec![]).to_bytes()).unwrap();
        if let Some(bytes) = shard {
            st.publish_shard(&plan, Phase::Map, 1, &o.id, bytes).unwrap();
        }
        let run_path = st
            .publish_run(&plan, Phase::Map, 1, STARTED, &hand_run(plan, jobs).to_bytes())
            .unwrap();
        drop(st);
        xtask::perf::load(&run_path).unwrap()
    };

    let sh_ok = ok_shard(o.id, 0).to_bytes();
    let sh_ok_id = id(&sh_ok);
    let job_with = |end, shard| Job {
        observer: o.id,
        attempt: 1,
        end,
        shard,
        verify: None,
        queued_ns: 0,
        wall_ns: 1,
        cpu_ns: 1,
        peak_rss: 1,
        estimate: 1,
    };

    // Singular ok message on a 1-observer plan.
    let loaded = make_store("s-ok", vec![job_with(End::Completed, Some(sh_ok_id))], Some(&sh_ok));
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(outcome, rename::Outcome::Ok("1 of 1 observer ok, 0 not_a_compile".into()));
    assert!(lines.is_empty());

    // (a) Observer with no job (`Side::NoJob`).
    let loaded = make_store("s-no-job", vec![], None);
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail("1 observer not ok beyond the expected 0, 0 not_a_compile".into())
    );
    assert_eq!(lines, ["  a.cpp: no job"]);

    // (b) Missing shard (`Side::Absent`): job names a shard id, store has no shard file.
    let loaded = make_store("s-absent", vec![job_with(End::Completed, Some(sh_ok_id))], None);
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail("1 observer not ok beyond the expected 0, 0 not_a_compile".into())
    );
    assert_eq!(lines, ["  a.cpp: missing shard"]);

    // (c) Shard from another run (`Side::Other`): store holds an `ok` shard,
    // but the job names a different shard content id.
    let other_sh = ok_shard(o.id, 1).to_bytes();
    assert_ne!(id(&other_sh), sh_ok_id);
    let loaded =
        make_store("s-other", vec![job_with(End::Completed, Some(sh_ok_id))], Some(&other_sh));
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail("1 observer not ok beyond the expected 0, 0 not_a_compile".into())
    );
    assert_eq!(lines, ["  a.cpp: other shard"]);

    // (d) Job with no shard (`Side::NoShard`): even if an `ok` shard exists in the store,
    // the job's last attempt ended crashed with `shard: None`.
    let loaded = make_store("s-no-shard", vec![job_with(End::Crashed, None)], Some(&sh_ok));
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail("1 observer not ok beyond the expected 0, 0 not_a_compile".into())
    );
    assert_eq!(lines, ["  a.cpp: no shard (crashed)"]);

    // (e) No map run record in `TransformRun`.
    let w = World::new("rename-cov-no-map-run");
    let mut run = Run1::of(State::Verified);
    run.no_map_run = true;
    w.records(&run);
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    let c = checks(&out);
    assert_eq!(c[0], "check coverage: FAIL (the transform run record names no map run record)");
    assert_eq!(c[1], "check state: not run (an earlier check failed)");

    // (f) Listed `expected_unparsed` path not in plan (and `expected_excluded` not excluded).
    let loaded =
        make_store("s-absent-listed", vec![job_with(End::Completed, Some(sh_ok_id))], Some(&sh_ok));
    let listed_unparsed = vec![ExpectedUnparsed {
        path: "ghost.cpp".into(),
        status: Status::Diagnosed,
        reason: "not in plan".into(),
    }];
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &listed_unparsed, &[]);
    assert_eq!(
        outcome,
        rename::Outcome::Fail(
            "expected unparsed observer ghost.cpp is absent from plan, 0 not_a_compile".into()
        )
    );
    assert_eq!(lines, ["  ghost.cpp: absent from plan (expected diagnosed)"]);

    let listed_excluded = vec![ExpectedExcluded {
        path: "ghost.cpp".into(),
        reason: PlanReason::UnsupportedFlag,
        note: "not in plan".into(),
    }];
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &listed_excluded);
    assert_eq!(
        outcome,
        rename::Outcome::Fail(
            "expected excluded entry ghost.cpp is not excluded, 0 not_a_compile".into()
        )
    );
    assert_eq!(lines, ["  excluded ghost.cpp: not excluded (expected unsupported_flag)"]);
}

// §6.5 (WP-169 fix round 1, item 3): pre-flight `check_database` edge cases:
// (a) relative `file` that exists passes (resolved against `directory`),
// (b) `file` that is a directory fails,
// (c) relative `directory` fails.
#[test]
fn s6_5_preflight_database_edge_cases() {
    let w = World::new("rename-db-edges");
    let db_path = w.dir().join("build/compile_commands.json");

    // (a) Relative `file` that exists under `directory` MUST PASS.
    let db = Value::Array(vec![
        Value::Object(vec![
            ("directory".to_owned(), Value::Str(w.src.display().to_string())),
            ("file".to_owned(), Value::Str("a.cpp".to_owned())),
            ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
        ]),
        Value::Object(vec![
            ("directory".to_owned(), Value::Str(w.src.display().to_string())),
            ("file".to_owned(), Value::Str("sub/c.h".to_owned())),
            ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
        ]),
    ]);
    std::fs::write(&db_path, json::write_pretty(&db).unwrap()).unwrap();
    rename::check_database(&db_path).unwrap();
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&[]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");

    // (b) `file` that is a directory (both absolute and relative) MUST FAIL.
    let sub_dir = w.src.join("sub");
    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(w.src.display().to_string())),
        ("file".to_owned(), Value::Str(sub_dir.display().to_string())),
        ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
    ])]);
    std::fs::write(&db_path, json::write_pretty(&db).unwrap()).unwrap();
    let err = rename::check_database(&db_path).unwrap_err();
    assert_eq!(
        err,
        format!("1 database entry cannot run: {}: not a regular file", sub_dir.display())
    );

    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(w.src.display().to_string())),
        ("file".to_owned(), Value::Str("sub".to_owned())),
        ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
    ])]);
    std::fs::write(&db_path, json::write_pretty(&db).unwrap()).unwrap();
    let err = rename::check_database(&db_path).unwrap_err();
    assert_eq!(
        err,
        format!("1 database entry cannot run: {}: not a regular file", sub_dir.display())
    );

    // (c) Relative `directory` MUST FAIL even when `.` exists.
    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(".".to_owned())),
        ("file".to_owned(), Value::Str("a.cpp".to_owned())),
        ("arguments".to_owned(), Value::Array(vec![Value::Str("clang++".to_owned())])),
    ])]);
    std::fs::write(&db_path, json::write_pretty(&db).unwrap()).unwrap();
    let err = rename::check_database(&db_path).unwrap_err();
    assert_eq!(err, "1 database entry cannot run: .: not an absolute path");

    // Empty `directory` reports `entry 0: empty \`directory\``.
    let db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(String::new())),
        ("file".to_owned(), Value::Str("a.cpp".to_owned())),
    ])]);
    std::fs::write(&db_path, json::write_pretty(&db).unwrap()).unwrap();
    let err = rename::check_database(&db_path).unwrap_err();
    assert_eq!(err, "1 database entry cannot run: entry 0: empty `directory`");
}

// §6.5 (WP-169 fix round 1, item 6): `back` runs `check_database` on
// `rename-build/compile_commands.json` before invoking the inverse `slip rename`.
#[test]
fn s6_5_back_checks_database() {
    if !tools_present() {
        return;
    }
    let w = World::new("rename-back-bad-db");
    w.records(&Run1::of(State::Verified));
    let missing_dir = w.dir().join("missing-back-dir");
    let bad_db = Value::Array(vec![Value::Object(vec![
        ("directory".to_owned(), Value::Str(missing_dir.display().to_string())),
        ("file".to_owned(), Value::Str("a.cpp".to_owned())),
    ])]);
    std::fs::write(w.f.path("fake/back.bad_db"), json::write_pretty(&bad_db).unwrap()).unwrap();
    let (r, out) = w.run(&["--build"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check build: ok"), "{out}");
    assert!(
        out.contains(&format!(
            "check back: FAIL (database: 1 database entry cannot run: {}:",
            missing_dir.display()
        )),
        "{out}"
    );
    assert!(!w.log().contains("--write"), "slip rename --write must not run: {}", w.log());
}

/// WP-278 FU-2 (kills M-FU2): the corpus `--accept` judge (`clang_run`) MUST
/// run through `oracles::clang_command` (exact D1 spawn: `env_clear()`,
/// `TMPDIR` only, `--no-default-config` first, `-fsyntax-only`,
/// `-fno-crash-diagnostics`) AND verify judge identity against
/// `slip toolchain --json` (`realpath(judge) == realpath(kiln.clangxx)`),
/// refusing wrappers, copies, other drivers, or failed toolchain queries.
#[test]
fn wp278_fu2_corpus_judge_is_d1_shaped_and_verified() {
    // (a) Compiled stand-in judge (`fake-cargo`, no shell PWD/SHLVL): verify
    //     every pre-image and post-image spawn receives ONLY `TMPDIR` (under
    //     `rename/accept-tmp`) and `--no-default-config` as argv[0].
    {
        let w = World::new("wp278-fu2-exact-env");
        w.records(&Run1::of(State::Verified));
        let dumps = w.f.path("judge_dumps");
        std::fs::create_dir_all(&dumps).unwrap();
        let judge = w.f.path("bin/fakecxx");
        std::fs::remove_file(&judge).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-cargo"), &judge).unwrap();
        let mut cfg_path = judge.as_os_str().to_os_string();
        cfg_path.push(".cfg");
        // `slip toolchain --json` reports the compiled stand-in's real path
        // (mirroring `clang++-19 -> /usr/lib/llvm-19/bin/clang`), and it
        // answers `-v` with that path's directory, as clang does (WP-283).
        let judge_real = std::fs::canonicalize(&judge).unwrap();
        std::fs::write(
            PathBuf::from(cfg_path),
            format!(
                "dump_env_seq={}|judge\ninstalled_dir={}\n",
                dumps.display(),
                judge_real.parent().unwrap().display()
            ),
        )
        .unwrap();
        std::fs::write(w.f.path("fake/toolchain.clangxx"), judge_real.to_string_lossy().as_bytes())
            .unwrap();

        let (r, out) = w.run(&["--accept", "-j", "1"]);
        assert!(matches!(r, Ok(true)), "D1 stand-in judge must pass:\n{r:?}\n{out}");

        // The driver's 4 identity probes (`-v` on `empty.cpp`, in their own
        // scratch TMPDIR under `accept-tmp`), then 3 observers × (pre, post)
        // = 10 spawns, every one D1-shaped.
        let mut count = 0usize;
        for idx in 0usize.. {
            let ep = dumps.join(format!("judge-{idx}.env"));
            if !ep.is_file() {
                break;
            }
            count += 1;
            let ap = dumps.join(format!("judge-{idx}.args"));
            let seen = xtask::ci::parse_nul_env(&std::fs::read(&ep).unwrap()).unwrap();
            assert_eq!(
                seen.len(),
                1,
                "spawn {idx} must clear env leaving ONLY TMPDIR, got: {seen:?}"
            );
            let tmpdir =
                seen.get(OsStr::new("TMPDIR")).expect("TMPDIR must be present").to_string_lossy();
            let probe = idx < 4;
            assert!(
                if probe {
                    tmpdir.contains("/rename/accept-tmp/.preflight-oracle-")
                } else {
                    tmpdir.ends_with("/rename/accept-tmp")
                },
                "spawn {idx} TMPDIR must point to rename/accept-tmp, got: {tmpdir}"
            );
            let raw_args = std::fs::read(&ap).unwrap();
            let argv: Vec<String> = raw_args
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect();
            assert_eq!(
                argv.first().map(String::as_str),
                Some("--no-default-config"),
                "spawn {idx} must pass --no-default-config first: {argv:?}"
            );
            assert!(
                argv.iter().any(|a| a == "-fsyntax-only")
                    && argv.iter().any(|a| a == "-fno-crash-diagnostics"),
                "spawn {idx} must pass -fsyntax-only and -fno-crash-diagnostics: {argv:?}"
            );
            let has_vfs = argv.iter().any(|a| a == "-ivfsoverlay");
            let is_probe = argv.iter().any(|a| a.ends_with("/empty.cpp"));
            assert!(argv.iter().any(|a| a == "-v"), "spawn {idx} must pass -v: {argv:?}");
            assert_eq!(
                (is_probe, has_vfs),
                (probe, !probe && idx % 2 == 1),
                "spawn {idx}: expected 4 probes, then pre, post in turn, got argv={argv:?}"
            );
        }
        assert_eq!(count, 10, "expected 10 judge spawns (4 probes, 3 units × pre/post)");
    }

    // (b) Real `clang++-19` with `--config-user-dir` holding `clang++.cfg`
    //     defining `-DZZ_FU2_CFG=1` AND ambient `CPATH`: D1's `--no-default-config`
    //     and `env_clear()` prevent both config and env from taking effect.
    {
        let sys_path = std::env::var_os("PATH").unwrap_or_default();
        let real_clang = std::env::split_paths(&sys_path)
            .map(|d| d.join("clang++-19"))
            .find(|p| p.is_file())
            .expect("clang++-19 on PATH");
        let real_clang_canon = std::fs::canonicalize(&real_clang).unwrap();

        let w = World::new("wp278-fu2-real-d1");
        let cfg_dir = w.f.path("user_cfg");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::write(cfg_dir.join("clang++.cfg"), "-DZZ_FU2_CFG=1\n").unwrap();
        let cfg_flag = format!("--config-user-dir={}", cfg_dir.display());
        let src_a = w.src.join("a.cpp");
        std::fs::write(
            &src_a,
            "#ifdef ZZ_FU2_CFG\n#error default config was read\n#endif\nint ok = 0;\n",
        )
        .unwrap();
        // Control: raw `clang++-19` without `--no-default-config` reads `clang++.cfg` and rejects.
        let ctrl = std::process::Command::new(&real_clang)
            .args([cfg_flag.as_str(), "-fsyntax-only"])
            .arg(&src_a)
            .current_dir(&w.src)
            .output()
            .unwrap();
        assert!(!ctrl.status.success(), "control: plain clang++ must read clang++.cfg");

        // Replace `bin/fakecxx` with a symlink to real `clang++-19` and point
        // `toolchain.clangxx` at its real binary.
        let fakecxx = w.f.path("bin/fakecxx");
        std::fs::remove_file(&fakecxx).unwrap();
        std::os::unix::fs::symlink(&real_clang, &fakecxx).unwrap();
        std::fs::write(
            w.f.path("fake/toolchain.clangxx"),
            real_clang_canon.to_string_lossy().as_bytes(),
        )
        .unwrap();
        std::fs::write(w.f.path("fake/toolchain.search"), common::real_search_json(&real_clang))
            .unwrap();

        // Build the 3-unit plan with `--config-user-dir=<cfg_dir>` on every
        // command: pre-image `a.cpp` rejects if `ZZ_FU2_CFG` is defined while
        // post-image (`POST`) does not, so omitting `--no-default-config` makes
        // pre exit 1 and post exit 0 (failing `--accept`).
        let mut run = Run1::of(State::Verified);
        run.extra_argv = vec![cfg_flag.into_bytes()];
        w.records(&run);

        let (r, out) = w.run(&["--accept", "--skip-census", "-j", "1"]);
        assert!(
            matches!(r, Ok(true)),
            "real clang++-19 through D1 clang_run must ignore clang++.cfg:\n{r:?}\n{out}"
        );
        assert!(out.contains("check accept: ok (3 commands; 1 rejected on both"), "{out}");
    }
}

/// A mixed plan has to identify both drivers before running either judge.
#[test]
fn wp278_fu2_each_selected_driver_must_match_kiln() {
    for (tag, select_c, wrapper, toolchain_fails) in [
        ("both-identified", true, None, false),
        ("c-wrapper", true, Some("fakecc"), false),
        ("cxx-wrapper", true, Some("fakecxx"), false),
        ("cxx-only-wrapper", false, Some("fakecxx"), false),
        ("toolchain-fail", false, None, true),
    ] {
        let w = World::new(&format!("wp278-fu2-{tag}"));
        let mut plan = w.plan();
        if select_c {
            let observer = &mut plan.observers[0];
            observer.language = Language::C;
            observer.command.argv[0] = b"clang".to_vec();
            observer.command.argv[1] = b"-std=c17".to_vec();
            observer.id = observer.command.observer_id();
        }
        w.records_with_plan(&Run1::of(State::Verified), plan);

        // Give each compiler name its own link to the identified executable,
        // so replacing either link leaves the other driver's identity intact.
        let clang = w.f.path("bin/identified-clang");
        std::fs::rename(w.f.path("bin/fakecxx"), &clang).unwrap();
        std::fs::remove_file(w.f.path("bin/fakecc")).unwrap();
        for name in ["fakecc", "fakecxx"] {
            std::os::unix::fs::symlink(&clang, w.f.path(&format!("bin/{name}"))).unwrap();
        }
        std::fs::write(w.f.path("fake/toolchain.clangxx"), clang.as_os_str().as_encoded_bytes())
            .unwrap();

        let marker = w.f.path("unidentified-judge-ran");
        let mut expected = Vec::new();
        if let Some(wrapper) = wrapper {
            let path = w.f.path(&format!("bin/{wrapper}"));
            std::fs::remove_file(&path).unwrap();
            common::write_executable(
                &path,
                format!(
                    "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\necho ran > '{}'\nexec '{}' \"$@\"\n",
                    marker.display(),
                    clang.display(),
                ),
            )
            .unwrap();
            expected.push(format!("({} ->", path.display()));
            expected.push("is not the clang++ of Kiln's selected LLVM".to_owned());
        }
        if toolchain_fails {
            std::fs::write(w.f.path("fake/toolchain.fail"), "1").unwrap();
            expected.push("toolchain --json` failed".to_owned());
        }

        let (result, out) = w.run(&["--accept", "-j", "1"]);
        if expected.is_empty() {
            assert!(matches!(result, Ok(true)), "{tag}: {result:?}\n{out}");
            assert!(out.contains("check accept: ok (3 commands"), "{out}");
        } else {
            assert!(matches!(result, Ok(false)), "{tag}: {result:?}\n{out}");
            assert!(out.contains("check accept: FAIL"), "{out}");
            for needle in expected {
                assert!(out.contains(&needle), "{tag}: expected `{needle}` in:\n{out}");
            }
            assert!(!marker.exists(), "{tag}: unidentified judge ran");
            assert!(!w.f.path("fake/clang.log").exists(), "{tag}: judge ran before identity check");
        }
    }
}

/// Identity is required for every driver a plan runs. An unused C driver
/// cannot change the verdict of a C++-only plan.
#[test]
fn wp278_fu2_unused_compiler_does_not_decide_accept() {
    for (label, install_wrapper) in [("absent", false), ("other-driver", true)] {
        let w = World::new(&format!("wp278-fu2-unused-cc-{label}"));
        w.records(&Run1::of(State::Verified));
        let cc = w.f.path("bin/fakecc");
        let marker = w.f.path("unused-cc-ran");
        std::fs::remove_file(&cc).unwrap();
        if install_wrapper {
            common::write_executable(
                &cc,
                format!(
                    "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n: > '{}'\nexit 99\n",
                    marker.display()
                ),
            )
            .unwrap();
        }
        let (result, out) = w.run(&["--accept", "-j", "1"]);
        assert!(matches!(result, Ok(true)), "{label}: {result:?}\n{out}");
        assert!(out.contains("check accept: ok (3 commands"), "{out}");
        assert!(!marker.exists(), "{label}: the unused C driver ran");
    }
}

/// Fix round 1, WA-2 (review probe `zz_review283_build_uses_an_unidentified_c_driver`):
/// `--build` compiles with both `CMake` drivers, so both are identified before
/// anything is configured, whatever the plan judged. A C driver that is not
/// Kiln's `clang++` refuses the build of a C++-only plan whose accept passed,
/// and `cmake` never runs.
#[test]
fn wp283_build_identifies_the_c_driver_the_plan_does_not_judge() {
    if !tools_present() {
        return;
    }
    let w = World::new("wp283-build-cc");
    std::fs::remove_file(w.f.path("bin/fakecc")).unwrap();
    common::write_executable(&w.f.path("bin/fakecc"), "#!/bin/sh\nexit 0\n").unwrap();
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&["--accept", "--build", "-j", "2"]);
    assert!(matches!(r, Ok(false)), "{r:?}\n{out}");
    assert!(out.contains("check accept: ok (3 commands"), "the plan's judge is identified:\n{out}");
    assert!(out.contains("check build: FAIL (build: clang oracle ("), "{out}");
    assert!(out.contains("is not the clang++ of Kiln's selected LLVM"), "{out}");
    let log = w.log();
    assert!(!log.contains("cmake "), "configured before the drivers were identified:\n{log}");
    // The neighbouring legitimate case: the same run with the C driver a
    // link to Kiln's clang++ builds.
    let w = World::new("wp283-build-cc-control");
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&["--accept", "--build", "-j", "2"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let progress = "no jobserver fifo: make runs one job";
    assert!(out.contains(&format!("step generate: started ({progress};")), "{out}");
    assert!(out.contains(&format!("step build: started (make all; {progress};")), "{out}");
    for tool in ["make-gen", "make-all"] {
        let vars = build_fixture::recorded(&w.f.path(&format!("fake/{tool}.env")));
        assert!(!vars.contains_key(OsStr::new("MAKEFLAGS")), "{tool}: {vars:?}");
    }
    let log = w.log();
    assert!(
        log.contains(&format!("-DCMAKE_C_COMPILER={}", w.f.path("bin/fakecc").display())),
        "{log}"
    );
}

/// Fix round 1, WA-2 (review probe `zz_review283_build_without_accept_identifies_nothing`):
/// `--build` without `--accept` identifies its drivers too. Drivers that are
/// the file Kiln names but do not answer as clang (`-v` reports nothing) are
/// refused before `cmake` runs; so is a C++ driver that is another file.
#[test]
fn wp283_build_without_accept_identifies_both_drivers() {
    if !tools_present() {
        return;
    }
    for (tag, which) in
        [("both-silent", ["fakecc", "fakecxx"].as_slice()), ("cxx-other", &["fakecxx"])]
    {
        let w = World::new(&format!("wp283-build-only-{tag}"));
        for n in which {
            std::fs::remove_file(w.f.path(&format!("bin/{n}"))).unwrap();
            common::write_executable(&w.f.path(&format!("bin/{n}")), "#!/bin/sh\nexit 0\n")
                .unwrap();
        }
        if which.len() == 1 {
            // Kiln names another file than the C++ driver now is.
            let other = w.f.path("bin/kiln-clang");
            common::write_executable(&other, CLANG.replace("@DIR@", "/nonexistent")).unwrap();
            std::fs::write(
                w.f.path("fake/toolchain.clangxx"),
                std::fs::canonicalize(&other).unwrap().as_os_str().as_encoded_bytes(),
            )
            .unwrap();
        }
        w.records(&Run1::of(State::Verified));
        let (r, out) = w.run(&["--build"]);
        assert!(matches!(r, Ok(false)), "{tag}: {r:?}\n{out}");
        assert!(out.contains("check build: FAIL (build: "), "{tag}: {out}");
        assert!(!w.log().contains("cmake "), "{tag}: configured unidentified:\n{}", w.log());
    }
}

/// Re-check 1 WA-1: make options without a FIFO leave the build environment
/// at its base list.
#[test]
fn wp283_hostile_makeflags_do_not_enter_build_env() {
    let path = OsStr::new("/bin:/usr/bin");
    let tmp = Path::new("/tmp");
    let expected = build_fixture::expected(path, tmp, None);
    let cases = [
        "n",
        "i",
        "t",
        "k",
        "--ignore-errors",
        "-- X=1",
        "-B",
        "-o a.cpp",
        "-W a.cpp",
        "--eval=all: ; true",
        "-f /absent.mk",
        "-C /absent",
        "-e -- CXX=wrong",
    ];
    for flags in cases {
        let jobs = Jobserver::of_caller(Some(OsStr::new(flags)))
            .unwrap_or_else(|error| panic!("{flags:?}: {error}"));
        assert_eq!(jobs, Jobserver::None, "{flags:?}");
        let build_env = BuildEnv::new(path, tmp, &jobs).unwrap();
        assert_eq!(build_env.vars(), &expected, "{flags:?}");
    }
}

/// Both make conductors receive one literal FIFO authorization word.
#[test]
fn wp283_build_makeflags_is_the_fifo_word_only() {
    let w = World::new("wp283-build-makeflags");
    w.records(&Run1::of(State::Verified));
    let fifo = w.f.path("jobs");
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let auth = format!("--jobserver-auth=fifo:{}", fifo.display());
    let makeflags = format!("ni -j2 {auth} -- CXX_FLAGS=-no-canonical-prefixes");
    let result =
        w.run_build_cli(std::collections::BTreeMap::from([("MAKEFLAGS".into(), makeflags.into())]));
    assert!(result.status.success(), "{result:?}");
    let out = String::from_utf8(result.stdout).unwrap();
    for tool in ["make-gen", "make-all"] {
        let vars = build_fixture::recorded(&w.f.path(&format!("fake/{tool}.env")));
        assert_eq!(
            vars.get(OsStr::new("MAKEFLAGS")).map(OsString::as_os_str),
            Some(OsStr::new(&auth)),
            "{tool}"
        );
    }
    let progress = "jobs from the MAKEFLAGS jobserver fifo";
    assert!(out.contains(&format!("step generate: started ({progress};")), "{out}");
    assert!(out.contains(&format!("step build: started (make all; {progress};")), "{out}");
}

/// The tool wrappers record the environment of the shell at exec, before
/// shell variables are added. The inverse patch is a separate slip subject.
#[test]
fn wp283_build_env_equals_its_list_under_a_hostile_caller() {
    let corpora = CORPORA.replace("[\"gen\"]", "[\"gen\", \"gen:extra.h\"]");
    let w = World::with_corpora("wp283-build-env", &corpora);
    w.records(&Run1::of(State::Verified));
    w.f.write("extra.mk", "all:\n\t@true\n");
    let path = w.env().path.unwrap();
    for (tool, record) in [("patch", "[ \"$1\" != -R ]"), ("df", "true")] {
        let real = corpus::find_tool(tool, std::env::var_os("PATH").as_deref()).unwrap();
        let env = w.f.path(&format!("fake/{tool}.env"));
        let script = format!(
            "#!/bin/sh\nif {record}; then cat /proc/$$/environ > '{}'; fi\nexec '{}' \"$@\"\n",
            env.display(),
            real.display()
        );
        common::write_executable(&w.f.path(&format!("bin/{tool}")), script).unwrap();
    }
    let fifo = w.f.path("jobs");
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let flags = format!("--jobserver-auth=fifo:{}", fifo.display());
    let mut caller = build_fixture::hostile(w.f.root());
    caller.insert("MAKEFLAGS".into(), format!("ni -j2 {flags} -- CXX_FLAGS=-DINJECTED").into());
    let result = w.run_build_cli(caller);
    assert!(result.status.success(), "{result:?}");
    let tmp = w.dir().join("rename/build-tmp");
    let want = build_fixture::expected(&path, &tmp, Some(flags.as_ref()));
    for tool in ["df", "patch", "cmake", "make-gen", "make-file", "make-all"] {
        let actual = build_fixture::recorded(&w.f.path(&format!("fake/{tool}.env")));
        assert_eq!(actual, want, "{tool}");
    }
    assert!(!tmp.exists(), "rename removes its build scratch");
}

/// WP-283 T5: a build's own probe must report its installation with no config,
/// even when both drivers passed the direct oracle probes.
#[test]
fn wp283_build_probe_refuses_a_configuration_file() {
    if !tools_present() {
        return;
    }
    let both = "build-probe.c\nbuild-probe.cpp\n";
    for (tag, config, expected_probes) in [
        ("c-config", "build-probe.c\n", "build-probe.c\n"),
        ("cxx-config", "build-probe.cpp\n", both),
        ("control", "", both),
    ] {
        let w = World::new(&format!("wp283-build-probe-{tag}"));
        w.records(&Run1::of(State::Verified));
        std::fs::write(w.f.path("fake/build.config"), config).unwrap();
        let (result, out) = w.run(&["--build"]);
        let probes = std::fs::read_to_string(w.f.path("fake/build-probe.log")).unwrap();
        assert_eq!(probes, expected_probes, "{tag}: {out}");
        if config.is_empty() {
            assert!(matches!(result, Ok(true)), "{tag}: {result:?}\n{out}");
            assert!(w.log().contains("cmake "), "{tag}: {out}");
        } else {
            assert!(matches!(result, Ok(false)), "{tag}: {result:?}\n{out}");
            assert!(out.contains("check build: FAIL (build: clang oracle ("), "{tag}: {out}");
            assert!(
                out.contains("reported `Configuration file:` for /x/clang++.cfg"),
                "{tag}: {out}"
            );
            assert!(!w.log().contains("cmake "), "{tag}: configured before refusal\n{out}");
        }
    }
}

/// Fix round 1, SF-2 (the review's R-REN-IGN and R-STATUS): each verdict run
/// of `--accept` is refused unless that very run reports the identified
/// `InstalledDir:`. A stand-in that passes identity but reports another
/// directory on one unit's verdict run, or exits 1 reporting none, refuses
/// the accept and names the unit; the same stand-in on no unit passes.
#[test]
fn wp283_accept_refuses_a_verdict_run_reporting_another_installation() {
    for (tag, file, units, needle) in [
        ("wrong", "installed.wrong.units", "b.cpp\n", "reports InstalledDir /opt/elsewhere/bin"),
        ("none", "installed.none", "b.cpp\n", "reported no single `InstalledDir:` line"),
        ("control", "installed.none", "", ""),
    ] {
        let w = World::new(&format!("wp283-accept-installdir-{tag}"));
        w.records(&Run1::of(State::Verified));
        std::fs::write(w.f.path("fake/installed.wrong"), "/opt/elsewhere/bin").unwrap();
        std::fs::write(w.f.path(&format!("fake/{file}")), units).unwrap();
        let (r, out) = w.run(&["--accept", "-j", "1"]);
        if needle.is_empty() {
            assert!(matches!(r, Ok(true)), "{tag}: {r:?}\n{out}");
            assert!(out.contains("check accept: ok (3 commands"), "{tag}: {out}");
            continue;
        }
        assert!(matches!(r, Ok(false)), "{tag}: {r:?}\n{out}");
        let b = w.src.join("b.cpp").display().to_string();
        assert!(out.contains("check accept: FAIL (accept: clang oracle ("), "{tag}: {out}");
        assert!(out.contains(&format!("run with the arguments of {b} {needle}")), "{tag}: {out}");
    }
}

/// WP-283 T6: both accepted and rejected clang statuses carry an identity
/// report. A reported config invalidates either verdict.
#[test]
fn wp283_accept_refuses_a_run_reporting_a_configuration_file() {
    for (tag, config_units, rejected_units) in
        [("exit-zero", "b.cpp\n", ""), ("exit-one", "b.cpp\n", "b.cpp\n"), ("control", "", "")]
    {
        let w = World::new(&format!("wp283-accept-config-{tag}"));
        w.records(&Run1::of(State::Verified));
        std::fs::write(w.f.path("fake/config.units"), config_units).unwrap();
        std::fs::write(w.f.path("fake/reject"), rejected_units).unwrap();
        let (result, out) = w.run(&["--accept", "-j", "1"]);
        if config_units.is_empty() {
            assert!(matches!(result, Ok(true)), "{tag}: {result:?}\n{out}");
            assert!(out.contains("check accept: ok (3 commands"), "{tag}: {out}");
        } else {
            let b = w.src.join("b.cpp");
            assert!(matches!(result, Ok(false)), "{tag}: {result:?}\n{out}");
            assert!(
                out.contains(&format!(
                    "run with the arguments of {} reported `Configuration file:` for /x/clang++.cfg",
                    b.display()
                )),
                "{tag}: {out}"
            );
        }
    }
}

/// `corpus rename` shares ownership resolution with `corpus migrate`:
/// `<corpus>/build` is passed as `--rebuilt` by default (and remapped to
/// `rename-build` in `back`), and explicit `--readonly`, `--rebuilt`, and
/// `--dependent` flags resolve relative to `<corpus>/`, forward to `slip rename`,
/// and remap into the copy/build trees for `back`.
#[test]
fn s6_5_ownership_rebuilt_readonly_and_dependent_forwarded() {
    // 1. Default run: `--rebuilt <corpus>/build` is added automatically and
    //    remapped to `<corpus>/rename-build` in `back`.
    let w = World::new("rename-default-rebuilt");
    w.records(&Run1::of(State::Verified));
    let (r, out) = w.run(&["--build", "-j", "2"]);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    let log = w.log();
    let dir = w.dir().display().to_string();
    let forward = log.lines().find(|l| l.starts_with("rename --from lib::f")).unwrap();
    let back = log.lines().find(|l| l.starts_with("rename --from lib::h")).unwrap();
    assert!(forward.contains(&format!("--rebuilt {dir}/build")), "{forward}");
    assert!(!forward.contains("--dependent"), "{forward}");
    assert!(back.contains(&format!("--rebuilt {dir}/rename-build")), "{back}");
    assert!(!back.contains("--dependent"), "{back}");

    // 2. Explicit `--readonly`, `--rebuilt`, and `--dependent`: relative paths
    //    resolve under `<corpus>/` (matching `corpus migrate`) and remap in `back`.
    let w2 = World::new("rename-explicit-ownership");
    w2.records(&Run1::of(State::Verified));
    std::fs::create_dir_all(w2.src.join("third_party")).unwrap();
    std::fs::create_dir_all(w2.dir().join("build/gen")).unwrap();
    let ext_ro = w2.f.path("external-ro");
    std::fs::create_dir_all(&ext_ro).unwrap();
    let (r2, out2) = w2.run(&[
        "--readonly",
        "src/third_party",
        "--readonly",
        ext_ro.to_str().unwrap(),
        "--rebuilt",
        "build/gen",
        "--dependent",
        "leave",
        "--build",
        "-j",
        "2",
    ]);
    assert!(matches!(r2, Ok(true)), "{r2:?}\n{out2}");
    let log2 = w2.log();
    let dir2 = w2.dir().display().to_string();
    let forward2 = log2.lines().find(|l| l.starts_with("rename --from lib::f")).unwrap();
    let back2 = log2.lines().find(|l| l.starts_with("rename --from lib::h")).unwrap();
    assert!(forward2.contains(&format!("--readonly {dir2}/src/third_party")), "{forward2}");
    assert!(forward2.contains(&format!("--readonly {}", ext_ro.display())), "{forward2}");
    assert!(forward2.contains(&format!("--rebuilt {dir2}/build/gen")), "{forward2}");
    assert!(forward2.contains("--dependent leave"), "{forward2}");
    assert!(back2.contains(&format!("--readonly {dir2}/rename-copy/third_party")), "{back2}");
    assert!(back2.contains(&format!("--readonly {}", ext_ro.display())), "{back2}");
    assert!(back2.contains(&format!("--rebuilt {dir2}/rename-build/gen")), "{back2}");
    assert!(back2.contains("--dependent leave"), "{back2}");

    // 3. Invalid and duplicate `--dependent` are usage errors before slip runs.
    let w3 = World::new("rename-bad-dependent");
    w3.records(&Run1::of(State::Verified));
    for bad in
        [&["--dependent", "bogus"][..], &["--dependent", "offer", "--dependent", "leave"][..]]
    {
        let (res, _) = w3.run(bad);
        assert!(matches!(res, Err(Failure::Usage(_))), "{bad:?}: {res:?}");
    }
    assert!(w3.log().is_empty());
}
