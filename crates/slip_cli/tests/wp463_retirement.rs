//! Exercise the real --site-ladders coordinator with one controlled verify
//! answer. An unchanged source normally answers its own slots correctly.
//! Plant a different binding in the real worker result before publication,
//! with no race against the coordinator and no switch in the shipped CLI.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/built.rs"]
mod built;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_cli::args::{self, Invocation};
use slip_cli::worker::VerifyTask;
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{Job, PostImage, ServeOptions, Task, serve};
use slip_model::json::{self, Value};
use slip_model::overlay::Overlay;
use slip_model::spellings::{Failed, Span};
use slip_model::{Digest, FileRef, Phase, Shard};
use std::env;
use std::fs;
use std::process::ExitCode;

// The macro prevents a fresh plan from splitting the opening around
// pick. Otherwise it can requalify the use and never enter withdrawal.
const HEADER: &str = "namespace legacy { int pick(int);\n#define namespace namespace\nstruct A { friend int ignored(decltype(pick(1))); }; }\n#undef namespace\n";
const START: u64 = 1 << 63;

struct Probe {
    verify: VerifyTask,
    mode: String,
    diagnostics: std::path::PathBuf,
}

impl Task for Probe {
    fn run(&mut self, job: &Job) -> Result<Shard, String> {
        let mut shard = self.verify.run(job)?;
        if self.mode.starts_with("gate_") {
            if job.phase == Phase::Verify
                && job.round == FINAL
                && job.observer.main.path.ends_with(b"/b.cpp")
            {
                self.final_placement(job, &shard);
            }
            return Ok(shard);
        }
        if job.phase != Phase::Verify || !job.observer.main.path.ends_with(b"/m.cpp") {
            return Ok(shard);
        }
        if self.mode.ends_with("_map") && shard.outcome.status == slip_model::Status::Diagnosed {
            self.drop_sites(&shard);
        }
        if self.mode == "missing_placement" && job.round == START + 3 {
            // Drop just the retired reader's final sidecar. The live
            // reader still moves spare and supplies its own evidence.
            let id = slip_model::formats::content_id(&shard.to_bytes()).unwrap();
            fs::remove_file(self.diagnostics.join(format!("{id}.placement"))).unwrap();
        }
        let written = slip_model::formats::content_id(&shard.to_bytes()).unwrap();
        let PostImage::Overlay(id) = &job.post.as_ref().unwrap().image else { panic!() };
        let store = Store::open(job.store_path(), Access::Shared).unwrap();
        let bytes = store.read_object(Object::Overlay, id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        let lo = HEADER.find("pick(1)").unwrap() as u64;
        let role = overlay.spelling_roles.iter().find(|role| {
            let file = overlay.spellings[role.spelling as usize].file as usize;
            role.observer == shard.observer
                && role.pre_lo == lo
                && role.candidate_only
                && overlay.files[file].path.ends_with(b"/slot.h")
        });
        if let Some(role) = role
            && !self.mode.ends_with("_map")
        {
            let slot = role.spelling;
            let s = shard.spellings.as_mut().unwrap();
            assert!(s.held.iter().any(|span| slot >= span.first && slot < span.first + span.count));
            let mut kept = Vec::new();
            for span in &s.held {
                if slot < span.first || slot >= span.first + span.count {
                    kept.push(*span);
                    continue;
                }
                if span.first < slot {
                    kept.push(Span { first: span.first, count: slot - span.first });
                }
                if slot + 1 < span.first + span.count {
                    kept.push(Span { first: slot + 1, count: span.first + span.count - slot - 1 });
                }
            }
            s.held = kept;
            s.failed.push(Failed {
                index: slot,
                found: Some(Digest([71; 32])),
                name: "other::pick".into(),
            });
            s.failed.sort_by_key(|failed| failed.index);
            for counter in &mut shard.counters {
                match counter.name.as_str() {
                    "verify.spelling.fails" => counter.value += 1,
                    "verify.spelling.holds" => counter.value -= 1,
                    _ => {}
                }
            }
        }
        if self.mode == "original_only" && job.round == START {
            // The changed original header has vanished from the reported
            // post inputs. Verification must refuse to retire the reader.
            let f = overlay.files.iter().find(|f| f.path.ends_with(b"/slot.h")).unwrap();
            assert_ne!(f.pre, f.post);
            let inputs = shard.inputs.as_mut().unwrap();
            assert!(inputs.iter().any(|i| i.path == f.path));
            inputs.retain(|i| i.path != f.path);
        }
        if self.mode == "changed_post" && job.round == START + 3 {
            let f = overlay.files.iter().find(|f| f.path.ends_with(b"/b.cpp")).unwrap();
            assert_ne!(f.pre, f.post);
            let inputs = shard.inputs.as_mut().unwrap();
            inputs.push(FileRef {
                path: f.path.clone(),
                size: f.post.size,
                content: f.post.content,
            });
            inputs.sort_by(|a, b| a.path.cmp(&b.path));
        }
        if self.mode == "wrong_map" && job.round == START {
            // A withdrawal changes the live overloads of choose. Before
            // returning the first verdict, make its stored map disagree
            // with the input set the real definition recheck will read.
            let bytes =
                store.read_shard(&job.plan, Phase::Map, 1, &job.observer.id).unwrap().unwrap();
            let mut original = Shard::from_bytes(&bytes).unwrap();
            let inputs = original.inputs.as_mut().unwrap();
            let mut extra = inputs.last().unwrap().clone();
            extra.path.extend_from_slice(b".extra");
            inputs.push(extra);
            store
                .publish_shard(&job.plan, Phase::Map, 1, &job.observer.id, &original.to_bytes())
                .unwrap();
        }
        self.keep_evidence(job, written, &shard);
        Ok(shard)
    }
}

impl Probe {
    /// Keep the original missing-attribution control. Deliver the actual
    /// diagnostic without its sites to force the terminal comparison: a file
    /// that does not decode is not a lost one. Successful rechecks keep
    /// their placement data.
    fn drop_sites(&self, shard: &Shard) {
        let id = slip_model::formats::content_id(&shard.to_bytes()).unwrap();
        let file = self.diagnostics.join(format!("{id}.ladder"));
        assert!(file.exists());
        fs::write(file, b"cut").unwrap();
    }

    /// The worker wrote its evidence for the shard as it was. A changed
    /// shard has another content id, so its evidence is written again.
    fn keep_evidence(&self, job: &Job, written: Digest, shard: &Shard) {
        use slip_model::wire::Encoder;
        let id = slip_model::formats::content_id(&shard.to_bytes()).unwrap();
        for kind in ["placement", "points"] {
            let file = self.diagnostics.join(format!("{written}.{kind}"));
            let Ok(bytes) = fs::read(file) else { continue };
            let head = |id: &Digest| {
                let mut e = Encoder::new();
                e.digest(&job.plan).digest(id);
                e.into_bytes()
            };
            let rows = bytes.strip_prefix(&head(&written)[..]).unwrap();
            let bytes = [&head(&id)[..], rows].concat();
            fs::write(self.diagnostics.join(format!("{id}.{kind}")), bytes).unwrap();
        }
    }
}

// WP-501. Two real banked passes and the last gate of the second image,
// which the gate refused before WP-610. Only b.cpp's last placement observation varies. m.cpp's vote
// for other() is untouched even when b.cpp loses its table entirely.
const FINAL: u64 = START + 4;

impl Probe {
    fn final_placement(&self, job: &Job, shard: &Shard) {
        use slip_model::wire::{Decoder, Encoder};
        let id = slip_model::formats::content_id(&shard.to_bytes()).unwrap();
        let file = self.diagnostics.join(format!("{id}.placement"));
        let bytes = fs::read(&file).unwrap();
        let mut d = Decoder::new(&bytes);
        assert_eq!(d.digest().unwrap(), job.plan);
        assert_eq!(d.digest().unwrap(), id);
        assert_eq!(d.count().unwrap(), 1);
        let spare = d.digest().unwrap();
        assert!(d.bool().unwrap());
        d.finish().unwrap();
        match self.mode.as_str() {
            "gate_stay" => {
                let mut e = Encoder::new();
                e.digest(&job.plan).digest(&id).count(1).digest(&spare).bool(false);
                fs::write(file, e.into_bytes()).unwrap();
            }
            "gate_missing" => fs::remove_file(file).unwrap(),
            "gate_complete" => {}
            _ => unreachable!(),
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Ok(mode) = env::var("WP463_PROBE") {
        if let Ok(Invocation::Worker(a)) = args::parse(&args)
            // Pass judges also publish the next survey. Leave them to
            // the real worker and intercept only the T(0) gate.
            && (!mode.starts_with("gate_") || a.migrate_sites_dir.is_none())
            && let Some(diagnostics) = a.verify_diagnostics_dir.as_ref()
        {
            let options = ServeOptions {
                tool: slip_cli::version_line(),
                stack_bytes: usize::try_from(a.worker_stack).unwrap_or(usize::MAX),
                max_jobs: a.worker_jobs,
            };
            let mut verify = VerifyTask::new(a.findings, a.locate);
            verify.configure_diagnostics(&a);
            let worker = Probe { verify, mode, diagnostics: diagnostics.clone() };
            serve(worker, &options, std::io::stdin(), std::io::stdout()).unwrap();
            return ExitCode::SUCCESS;
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    for mode in [
        "gate_complete",
        "gate_stay",
        "gate_missing",
        "private",
        "missing_placement",
        "shared",
        "independent",
        "original_only",
        "changed_post",
        "wrong_map",
        "matching_map",
    ] {
        if let Some(filter) = args.iter().find(|arg| !arg.as_encoded_bytes().starts_with(b"-"))
            && !format!("wp463_{mode}").contains(filter.to_str().unwrap())
        {
            continue;
        }
        if args.iter().any(|a| a == "--list") {
            println!("wp463_{mode}: test");
        } else if !args.iter().any(|a| a == "--ignored") {
            check(mode);
            println!("test wp463_{mode} ... ok");
        }
    }
    ExitCode::SUCCESS
}

fn check(mode: &str) {
    let root =
        scratch::Scratch::in_test_root_or_temp("wp463-retire").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    // The ladder repairs the qualified call on its first rung. Force a
    // real post-image diagnostic independent of that spelling: the
    // function name begins "int legacy::" only in the original namespace.
    let definition = if mode.ends_with("_map") {
        "namespace legacy { template<class T> int choose(T t) { return int(t); } int choose(int t) { static_assert(__PRETTY_FUNCTION__[4] == 'l'); return t; } }\ntemplate<class T> int call(T t) { return legacy::choose(t); }\nint instantiate() { return call(0); }\n"
    } else {
        ""
    };
    // A separate opening in the same file survives the first pin. Its
    // own write must be withdrawn before m.cpp can be at base.
    let extra = if mode == "independent" { "namespace legacy { int other(); }\n" } else { "" };
    fs::write(src.join("slot.h"), format!("{HEADER}{definition}{extra}")).unwrap();
    fs::write(src.join("m.cpp"), "#include \"slot.h\"\n").unwrap();
    let include = if mode == "shared" { "#include \"slot.h\"\n" } else { "" };
    fs::write(
        src.join("b.cpp"),
        format!("{include}namespace legacy {{ int spare() {{ return 1; }} }}\n"),
    )
    .unwrap();
    let gate = mode.starts_with("gate_");
    if gate {
        fs::write(src.join("m.cpp"), "namespace acme { using S=int; }\nnamespace legacy { struct S; int other(){return 4;} }\nint main(){return legacy::other();}\n").unwrap();
        fs::write(src.join("b.cpp"), "namespace legacy { int spare; }\n").unwrap();
    }
    let units = ["m.cpp", "b.cpp"];
    let cc = oracle::oracle().as_command_word().display();
    let db = units.map(|file| {
        let dir = src.display();
        format!(r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std=c++20","-c","{dir}/{file}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP463_PROBE", mode)
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(["--site-ladders", "--judge-rounds", if gate { "3" } else { "1" }])
        .args(if gate { &["--passes", "2"][..] } else { &[] })
        .arg("--db")
        .arg(src.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--vfs")
        .arg(root.join("vfs"))
        .arg("--patch")
        .arg(root.join("patch"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lost = matches!(mode, "gate_missing" | "missing_placement");
    assert_eq!(output.status.code(), Some(if lost { 70 } else { 0 }), "{stderr}");
    let result = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("patch")).unwrap();
    if lost {
        // The reader answered and its placement file is gone (WP-751).
        assert_eq!(result.get("stop_reason").unwrap().as_str(), Some("evidence_incomplete"));
        let [reader] = rows(&result, "evidence_lost") else { panic!("{result:?}") };
        let main = reader.get("main").unwrap().as_str().unwrap();
        let file = if gate { "/b.cpp" } else { "/m.cpp" };
        assert!(main.ends_with(file), "{main}");
        assert!(stderr.contains(reader.get("observer").unwrap().as_str().unwrap()), "{stderr}");
        for name in ["stayer_census", "sides"] {
            assert_eq!(result.get(name), Some(&Value::Null), "{name}");
        }
        for round in rows(&result, "rounds") {
            assert_eq!([round.get("movers"), round.get("stayers")], [Some(&Value::Null); 2]);
        }
    } else {
        assert!(result.get("evidence_lost").is_none());
    }
    if gate {
        assert_gate(mode, &result, &patch);
        let image = result.get("overlay").unwrap().as_str().unwrap();
        built::same_value(&root, image, &units, "program()", 44);
    } else {
        assert_outcome(mode, definition, &result, &patch);
    }
}

fn assert_gate(mode: &str, result: &Value, patch: &str) {
    let [a, b] = rows(result, "passes") else { panic!("{result:?}") };
    if mode != "gate_missing" {
        assert_eq!(a.get("movers_gained").unwrap().as_u64(), Some(2));
    }
    assert_eq!([a, b].map(|p| p.get("state").unwrap().as_str()), [Some("banked"); 2]);
    assert!(rows(result, "replays").is_empty());
    assert!(
        patch.contains("+namespace acme { int spare; }") && patch.contains("acme::other()"),
        "{patch}"
    );
    let [first, last] = rows(result, "rounds") else { panic!("{result:?}") };
    assert_eq!(last.get("publication").unwrap().get("verify_round").unwrap().as_u64(), Some(FINAL));
    assert_eq!(
        last.get("site_ladders").unwrap().get("placement_missing"),
        Some(&Value::Bool(mode == "gate_missing"))
    );
    if mode == "gate_missing" {
        return;
    }
    assert_eq!(first.get("movers").unwrap().as_u64(), Some(2));
    let expected = if mode == "gate_stay" { 1 } else { 2 };
    let census = result.get("stayer_census").unwrap();
    assert_eq!(census.get("movers").unwrap().as_u64(), Some(expected), "{census:?}");
    assert_eq!(census.get("stayers").unwrap().as_u64(), Some(3 - expected));
    assert_eq!(last.get("movers"), census.get("movers"));
    assert_eq!(last.get("stayers"), census.get("stayers"));
    assert_eq!(rows(result.get("sides").unwrap(), "movers").len() as u64, expected);
    assert_eq!(census.get("unexplained").unwrap().as_u64(), Some(2 - expected));
    if mode == "gate_stay" {
        assert!(
            rows(census, "rows")
                .iter()
                .any(|r| r.get("name").unwrap().as_str() == Some("legacy::spare")),
            "{census:?}"
        );
    }
}

fn assert_outcome(mode: &str, definition: &str, result: &Value, patch: &str) {
    let ladders = rows(result, "rounds")[0].get("site_ladders").unwrap();

    let events = rows(ladders.get("withdrawal").unwrap(), "events");
    if mode == "original_only" {
        // WP-477 makes a missing observer a named terminal failure.
        assert_eq!(result.get("stop_reason").unwrap().as_str(), Some("incomplete_verification"));
        let gate = rows(result, "rounds")[0].get("publication").unwrap();
        assert_eq!(gate.get("checked"), Some(&Value::Bool(false)));
        let [missing] = rows(gate, "missing") else { panic!("{gate:?}") };
        assert!(missing.get("main").unwrap().as_str().unwrap().ends_with("/m.cpp"));
        assert!(patch.is_empty());
        assert!(events.is_empty());
        assert!(rows(ladders, "sites").iter().all(|s| rows(s, "base_readers").is_empty()));
        let [pass] = rows(ladders, "blame") else { panic!("{ladders:?}") };
        assert_eq!(
            rows(pass, "no_verdict"),
            std::slice::from_ref(missing.get("observer").unwrap())
        );
        assert!(
            rows(pass.get("run_wide").unwrap(), "reasons").contains(&Value::Str("coverage".into()))
        );
        return;
    }
    let stopped = matches!(mode, "wrong_map" | "changed_post");
    if mode != "missing_placement" {
        assert_eq!(
            result.get("stop_reason").unwrap().as_str(),
            Some(if stopped { "pass_abandoned" } else { "refusal_free" })
        );
    }
    assert_eq!(patch.is_empty(), stopped);
    if stopped {
        let census = result.get("stayer_census").unwrap();
        assert_eq!(census.get("movers").unwrap().as_u64(), Some(0));
        assert!(rows(result.get("sides").unwrap(), "movers").is_empty());
        assert_eq!(rows(result, "rounds")[0].get("movers").unwrap().as_u64(), Some(0));
        assert_eq!(census.get("by_rule").unwrap().get("-:abandoned").unwrap().as_u64(), Some(1));
    }
    if mode.ends_with("_map") {
        assert_eq!(events.len(), 1);
        assert!(events[0].get("base_only").is_none());
        // The unattributed diagnostic gets a fresh terminal comparison
        // before withdrawal. Only a matching map permits the next check.
        assert!(rows(ladders, "pins").is_empty());
        assert_eq!(events[0].get("verify_round").unwrap().as_u64(), Some(START + 1));
        // Both namespace openings and the now-proposed qualified call.
        assert_eq!(events[0].get("writes").unwrap().as_u64(), Some(3));
        for pass in &rows(ladders, "blame")[..2] {
            let [failure] = rows(pass, "refutations") else { panic!("{pass:?}") };
            assert_eq!(failure.get("reason").unwrap().as_str(), Some("diagnostic"));
            assert_eq!(failure.get("blame").unwrap().as_str(), Some("unattributed"));
            let message =
                failure.get("evidence").unwrap().get("message").unwrap().as_str().unwrap();
            assert!(message.contains("__PRETTY_FUNCTION__"), "{message}");
        }
        let rounds: Vec<_> = rows(ladders, "blame")
            .iter()
            .map(|b| b.get("verify_round").unwrap().as_u64().unwrap())
            .collect();
        assert_eq!(
            rounds,
            if stopped { vec![START, START + 1] } else { vec![START, START + 1, START + 2] }
        );
        if !stopped {
            assert!(patch.contains("+namespace acme { int spare"));
            assert_eq!(ladders.get("placement_missing"), Some(&Value::Bool(false)));
            assert_eq!(rows(result.get("sides").unwrap(), "movers").len(), 1);
            let at = (HEADER.len() + definition.find("legacy::choose(t)").unwrap()) as u64;
            let call = rows(ladders, "sites")
                .iter()
                .find(|s| s.get("lo").unwrap().as_u64() == Some(at))
                .unwrap();
            assert_eq!(call.get("comparison").unwrap().as_str(), Some("confirmed"));
        }
        return;
    }
    assert_retirement(mode, result, ladders, events, patch, stopped);
}

fn assert_retirement(
    mode: &str,
    result: &Value,
    ladders: &Value,
    events: &[Value],
    patch: &str,
    stopped: bool,
) {
    // WP-489 re-plans with only the binding pinned. The two
    // co-writers of the old opening are not permanent pins.
    let [binding] = rows(ladders, "pins") else { panic!("{ladders:?}") };
    assert_eq!(binding.get("reason").unwrap().as_str(), Some("binding"));
    assert_eq!(binding.get("rung").unwrap().as_u64(), Some(0));
    assert_eq!(binding.get("lo").unwrap().as_u64(), Some(HEADER.find("pick(1)").unwrap() as u64));
    assert_eq!(binding.get("verify_round").unwrap().as_u64(), Some(START));
    assert!(rows(ladders, "shared_writes").is_empty());
    let [step] = rows(ladders, "replans") else { panic!("expected a fresh map") };
    assert_eq!(rows(step, "pins"), std::slice::from_ref(binding.get("key").unwrap()));
    // Losing one sidecar leaves the retirement and the patch as they are.
    // The run no longer knows the sides (WP-751).
    let sides = (mode != "missing_placement").then(|| result.get("sides").unwrap());
    if let Some(sides) = sides {
        assert!(rows(sides, "stayers").contains(binding.get("key").unwrap()));
        assert_eq!(rows(sides, "movers").len(), usize::from(!stopped));
        if !stopped {
            assert_eq!(ladders.get("placement_missing"), Some(&Value::Bool(false)));
        }
    } else {
        assert_eq!(ladders.get("placement_missing"), Some(&Value::Bool(true)));
    }
    assert_eq!(ladders.get("terminal_verify_round").unwrap().as_u64(), Some(START + 1));
    let withdrawal = ladders.get("withdrawal").unwrap();
    let checks: Vec<_> =
        rows(withdrawal, "recheck_rounds").iter().map(|x| x.as_u64().unwrap()).collect();
    let [writes, retirement] = events else { panic!("{mode} {events:?}") };
    let extra = usize::from(mode == "independent");
    assert_eq!(writes.get("writes").unwrap().as_u64(), Some(extra as u64));
    assert!(writes.get("base_only").is_none());
    let [file] = rows(writes, "files") else { panic!("{writes:?}") };
    assert!(file.as_str().unwrap().ends_with("/slot.h"));
    let held = rows(writes, "entities");
    assert_eq!(held.len(), 2 + extra);
    assert_eq!(held, rows(withdrawal, "entities"));
    for key in held {
        assert!(sides.is_none_or(|sides| rows(sides, "stayers").contains(key)));
        assert_ne!(binding.get("key"), Some(key));
    }
    assert_eq!(writes.get("verify_round").unwrap().as_u64(), Some(START + 1));
    assert_eq!(checks, [START + 2, START + 3]);
    let when = START + 2;
    assert_eq!(retirement.get("verify_round").unwrap().as_u64(), Some(when));
    assert_eq!(retirement.get("writes").unwrap().as_u64(), Some(0));
    assert!(rows(retirement, "files").is_empty());
    assert!(rows(retirement, "entities").is_empty());
    assert_eq!(rows(withdrawal, "readers"), rows(retirement, "readers"));
    assert_eq!(retirement.get("base_only"), Some(&Value::Bool(true)));
    let [reader] = rows(retirement, "readers") else { panic!("{retirement:?}") };
    let slot = rows(ladders, "sites")
        .iter()
        .find(|s| s.get("lo").unwrap().as_u64() == Some(HEADER.find("pick(1)").unwrap() as u64))
        .unwrap();
    assert_eq!(rows(slot, "base_readers"), std::slice::from_ref(reader));
    assert_eq!(slot.get("rung").unwrap().as_u64(), Some(0));
    if !stopped {
        assert_eq!(
            slot.get("comparison").unwrap().as_str(),
            Some(if mode == "shared" { "confirmed" } else { "reader" })
        );
        assert!(patch.contains("+namespace acme { int spare"));
        assert!(!patch.contains("+++ slot.h"));
    }
}

fn rows<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).unwrap().as_array().unwrap()
}
