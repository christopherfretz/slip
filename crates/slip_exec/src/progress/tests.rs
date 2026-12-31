//! `spec/landed/migrate/WP-1009.md`, with a clock that the test controls.

use super::*;

#[allow(clippy::duplicate_mod, reason = "the tests of the store and of the jobserver have it too")]
#[path = "../../../../tests/common/scratch.rs"]
mod scratch;

const MIB: u64 = 1 << 20;

fn s(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[allow(clippy::unnecessary_wraps, reason = "what a step takes")]
fn memory() -> Option<Memory> {
    Some(Memory { now: 812 * MIB, peak: 900 * MIB })
}

fn texts(lines: Vec<Line>) -> Vec<String> {
    lines.into_iter().map(|line| line.text).collect()
}

/// `line` with `#` for what the machine gives: the seconds, with one digit after the point,
/// and the memory of the top process. A figure of another form stays.
fn unmeasured(line: &str) -> String {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let tenths = |text: &str| {
        text.split_once('.')
            .is_some_and(|(all, tenth)| digits(all) && digits(tenth) && tenth.len() == 1)
    };
    let mut words: Vec<_> = line.split(' ').collect();
    for at in 1..words.len() {
        let (before, unit) = words.split_at_mut(at);
        let seconds = matches!(unit[0], "s" | "s,") && tenths(before[at - 1]);
        let top = before.ends_with(&["top", "process", before[at - 1]]);
        if seconds || (top && unit[0] == "MiB" && digits(before[at - 1])) {
            before[at - 1] = "#";
        }
    }
    words.join(" ")
}

/// §1: only a figure of the right form in its place is left out of a comparison.
#[test]
fn wp1051_a_figure_of_another_form_is_compared() {
    let line = "slip: [survey] done: 2 units, 10.1 s, top process 5 MiB";
    assert_eq!(unmeasured(line), "slip: [survey] done: 2 units, # s, top process # MiB");
    assert_eq!(unmeasured("map /src/b.cpp: 0.0 s, ok"), "map /src/b.cpp: # s, ok");
    for other in [
        "0.12 s",
        "1 s",
        ".1 s",
        "0. s",
        "-0.1 s",
        "0.1 ms",
        "peak 9 MiB",
        "top process MiB",
        "top process 5.5 MiB",
    ] {
        assert_eq!(unmeasured(other), other);
    }
}

/// §1: a step says at its start what it is about, and at its end how long it took.
#[test]
fn wp1009_a_step_says_when_it_starts_and_when_it_is_done() {
    let mut steps = Steps::default();
    let began = steps.begin("survey", Some(4), "units", s(1), memory());
    assert_eq!(texts(began), ["slip: [survey] start: 4 units"]);
    let next = steps.begin("steps file", None, "lines", s(3), memory());
    let done = "slip: [survey] done: 4 units, 2.0 s, top process 812 MiB";
    assert_eq!(texts(next), [done, "slip: [steps file] start"]);
    steps.count(7);
    // The memory is left out where nothing says it.
    let done = steps.close(End::Done, Duration::from_millis(3250), None);
    assert_eq!(texts(done), ["slip: [steps file] done: 7 lines, 0.2 s"]);
}

/// §1: a step that comes again has its number.
#[test]
fn wp1009_a_step_that_comes_again_is_numbered() {
    let mut steps = Steps::default();
    for n in 1..=2 {
        steps.next("plan");
        let began = steps.begin("plan #", Some(4), "units", s(0), None);
        assert_eq!(began.last().unwrap().text, format!("slip: [plan {n}] start: 4 units"));
        let began = steps.begin("plan #, read", Some(4), "readers", s(0), None);
        assert_eq!(began.last().unwrap().text, format!("slip: [plan {n}, read] start: 4 readers"));
    }
}

/// §1: a step that has failed says so, also if the run goes on to another one.
#[test]
fn wp1009_a_step_that_failed_is_not_done() {
    let mut steps = Steps::default();
    steps.begin("fold #", Some(4), "readers", s(0), None);
    let why = steps.failed("no answer");
    assert_eq!((&*why.text, why.detail), ("slip: [fold 1] failed: no answer", true));
    let next = texts(steps.begin("publication", None, "files", s(1), None));
    assert_eq!(next, ["slip: [fold 1] failed: 1.0 s", "slip: [publication] start"]);
    assert_eq!(texts(steps.close(End::Done, s(2), None)), ["slip: [publication] done: 1.0 s"]);
}

/// §2 (T5): every 30 s one line with what is done, what runs and the seconds.
#[test]
fn wp1009_a_step_says_every_thirty_seconds_how_far_it_is() {
    let mut steps = Steps::default();
    steps.begin("survey", Some(10), "units", s(100), None);
    let jobs: Vec<_> = (0..5).map(|n| steps.job("map", b"/src/a.cpp", s(100 + n))).collect();
    for id in &jobs[..3] {
        steps.job_ended(*id, true, "ok", s(110)).unwrap();
    }
    assert_eq!(steps.due(s(129), memory), []);
    let line = "slip: [survey] 3 of 10, 2 running, 30 s, top process 812 MiB";
    assert_eq!(texts(steps.due(s(130), memory)), [line]);
    assert_eq!(steps.due(s(159), memory), []);
    // A job that runs again is not done, and does not run.
    steps.job_ended(jobs[3], false, "crashed, runs again", s(159)).unwrap();
    let line = "slip: [survey] 3 of 10, 1 running, 60 s, top process 812 MiB";
    assert_eq!(texts(steps.due(s(160), memory)), [line]);

    // A step of the top process has no jobs, and one without a count has the seconds alone.
    steps.begin("fold #", Some(10), "readers", s(200), None);
    assert_eq!(texts(steps.due(s(230), || None)), ["slip: [fold 1] 30 s"]);
    steps.begin("survey, read", Some(10), "readers", s(300), None);
    let read = steps.counter();
    read.add();
    read.add();
    assert_eq!(texts(steps.due(s(331), || None)), ["slip: [survey, read] 2 of 10, 31 s"]);
}

/// §3 (T6): a slow job is named after 60 s, and every 5 minutes after that.
#[test]
fn wp1009_a_slow_unit_is_named() {
    let mut steps = Steps::default();
    steps.begin("plain map", Some(2), "units", s(0), None);
    steps.job("map", b"/src/quick.cpp", s(30));
    let slow = steps.job("map", b"/src/slow.cpp", s(10));
    let quick = 0;
    let mut named = |at| {
        let lines = texts(steps.due(s(at), || None));
        lines.into_iter().filter(|line| line.contains("still")).collect::<Vec<_>>()
    };
    assert_eq!(named(69), [""; 0]);
    assert_eq!(named(70), ["slip: [plain map] still running after 60 s: /src/slow.cpp"]);
    assert_eq!(named(90), ["slip: [plain map] still running after 60 s: /src/quick.cpp"]);
    assert_eq!(named(369), [""; 0]);
    assert_eq!(named(370), ["slip: [plain map] still running after 360 s: /src/slow.cpp"]);
    let ended = steps.job_ended(slow, true, "cpu 1.0 s, peak 9 MiB, ok", s(400)).unwrap();
    assert!(ended.detail);
    let said = "slip: [plain map] map /src/slow.cpp: 390.0 s, cpu 1.0 s, peak 9 MiB, ok";
    assert_eq!(ended.text, said);
    steps.job_ended(quick, true, "ok", s(400)).unwrap();
    assert_eq!(texts(steps.due(s(4000), || None)), ["slip: [plain map] 2 of 2, 0 running, 4000 s"]);
}

/// §4: a line is one line, whatever a path has in it.
#[test]
fn wp1009_a_line_end_in_a_path_ends_no_line() {
    let mut steps = Steps::default();
    steps.begin("survey", Some(1), "units", s(0), None);
    let id = steps.job("map", b"/src/a\nb.cpp", s(0));
    let line = steps.job_ended(id, true, "ok", s(1)).unwrap();
    assert_eq!(line.text, "slip: [survey] map /src/a?b.cpp: 1.0 s, ok");
}

/// §4: a signal leaves the step that it came in, and what ran.
#[test]
fn wp1009_an_interrupted_step_is_named() {
    let mut steps = Steps::default();
    assert_eq!(steps.interrupted(s(1), None), []);
    steps.begin("survey", Some(2), "units", s(10), None);
    steps.job("map", b"/src/a.cpp", s(11));
    let said = texts(steps.interrupted(s(15), None));
    let job = "slip: [survey] map /src/a.cpp: 4.0 s, interrupted";
    assert_eq!(said, [job, "slip: interrupted in [survey] after 5.0 s"]);
    assert_eq!(steps.ended()[0].name, "survey");
}

/// §5: the step times name no file and nothing of the source.
#[test]
fn wp1009_the_step_times_have_no_path() {
    let mut steps = Steps::default();
    steps.begin("survey", Some(1), "units", s(0), None);
    let id = steps.job("map", b"/src/secret.cpp", s(0));
    steps.job_ended(id, true, "ok", s(1));
    steps.begin("fold #", None, "readers", Duration::from_millis(1234), memory());
    steps.close(End::Failed, s(2), None);
    let doc = steps.times("failure", s(2));
    let text = json::write_pretty(&doc).unwrap();
    assert!(!text.contains("secret") && !text.contains('/'), "{text}");
    let rows = doc.get("steps").and_then(Value::as_array).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("wall_s"), Some(&Value::Float(1.234)));
    assert_eq!(rows[0].get("count"), Some(&Value::Int(1)));
    assert_eq!(rows[0].get("top_process_mib"), Some(&Value::Int(812)));
    assert_eq!(rows[1].get("count"), Some(&Value::Null));
    assert_eq!(doc.get("last_step"), Some(&Value::Str("fold 1".into())));
}

/// §4: a run that never writes its files leaves both as they are.
#[test]
fn wp1009_a_run_that_does_not_begin_its_files_leaves_them() {
    let dir = scratch::Scratch::in_temp("slip-wp1009-left").unwrap();
    let files = ["run.log", "run-times.json"].map(|name| dir.path().join(name));
    for file in &files {
        std::fs::write(file, "of another run").unwrap();
    }
    let [log, times] = files.clone().map(Some);
    let run = Run::start(To { quiet: true, log, times, ..To::default() });
    begin_uncounted("store", "");
    failed(|| "busy".into());
    run.finish(None);
    for file in &files {
        assert_eq!(std::fs::read_to_string(file).unwrap(), "of another run");
    }
}

/// §4: the days of the first line.
#[test]
fn wp1009_the_day_and_the_time_of_a_moment() {
    let at = |seconds| UNIX_EPOCH + s(seconds);
    assert_eq!((day(at(0)), clock(at(0))), ("1970-01-01".into(), "00:00:00".into()));
    assert_eq!(day(at(951_782_400)), "2000-02-29");
    assert_eq!(
        (day(at(1_735_689_599)), clock(at(1_735_689_599))),
        ("2024-12-31".into(), "23:59:59".into())
    );
}

/// §2, §4: a job that ends without a word no longer runs, and is not done. The log has what
/// was said, with its first line as [`describe`] has it, and nothing comes after the end.
#[test]
fn wp1009_a_run_writes_its_log_and_its_times() {
    let dir = scratch::Scratch::in_temp("slip-wp1009-log").unwrap();
    let (log, times) = (dir.path().join("run.log"), dir.path().join("run-times.json"));
    for file in [&log, &times] {
        std::fs::write(file, "of another run").unwrap();
    }
    let to =
        To { quiet: true, log: Some(log.clone()), times: Some(times.clone()), ..To::default() };
    let mut run = Run::start(To { first: "not read yet".into(), ..to });
    // This test says when a line is due, and not the thread of the run, which has the clock.
    let (stop, thread) = run.thread.take().unwrap();
    drop(stop);
    thread.join().unwrap();
    begin("survey", 2, "units");
    // Until the run has the store, both can be those of a run that goes on.
    for file in [&log, &times] {
        assert_eq!(std::fs::read_to_string(file).unwrap(), "of another run");
    }
    run.write_files();
    assert!(!times.exists());
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text[9..].starts_with("not read yet, started "), "{text}");
    assert!(text.ends_with(" slip: [survey] start: 2 units\n"), "{text}");
    describe("tool, -j 2");
    drop(jobs().begin("map", b"/src/a.cpp"));
    jobs().begin("map", b"/src/b.cpp").end(true, || "ok".into());
    let mut state = run.shared.lock();
    let since = state.steps.open.as_ref().unwrap().since;
    let due = state.steps.due(since + s(30), || None);
    drop(state);
    assert_eq!(texts(due), ["slip: [survey] 1 of 2, 0 running, 30 s"]);
    // Another thread can still have something to say then.
    let (shared, late) = (Arc::clone(&run.shared), jobs());
    run.finish(Some(1));
    shared.interrupted();
    late.note(|| "late".into());
    let text = std::fs::read_to_string(&log).unwrap();
    let mut lines = text.lines().map(|line| &line[9..]);
    assert!(lines.next().unwrap().starts_with("tool, -j 2, started "), "{text}");
    // The memory is there where the system says it.
    let top = Memory::read().map_or("", |_| ", top process # MiB");
    let rest = [
        "slip: [survey] start: 2 units",
        "slip: [survey] map /src/b.cpp: # s, ok",
        &format!("slip: [survey] done: 2 units, # s{top}"),
        "slip: end of the run: exit 1, # s",
    ];
    assert_eq!(lines.map(unmeasured).collect::<Vec<_>>(), rest, "{text}");
    let doc = json::parse(&std::fs::read(&times).unwrap()).unwrap();
    assert_eq!(doc.get("end"), Some(&Value::Str("exit 1".into())));
}
