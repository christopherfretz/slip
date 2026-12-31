//! WP-1009 (`spec/landed/migrate/WP-1009.md` §6): `slip rename` says where it is.
use super::*;

/// Whether `line` is there because of the time alone: a step says every 30 s how far it is
/// (§2), and names a job that has run for 60 s (§3). How many there are is the machine's.
fn by_the_clock(line: &str) -> bool {
    let Some((_, said)) = line.split_once("] ") else { return false };
    said.starts_with("still running after ")
        || (said.starts_with(|c: char| c.is_ascii_digit()) && said.contains(" s, top process "))
}

/// Each step says that it starts and that it is done, in order; `--quiet` says nothing,
/// and the rest of the output is the same.
#[test]
fn wp1009_a_rename_says_its_steps() {
    let ran = |name: &str, more: &[&str]| {
        let t = Tree::three_files(name);
        let plan = t.plan("store");
        let out = rename(&t, &plan, &[&["--write"], more].concat());
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_eq!(out.forms(), summary("written 3 file(s)"), "{out:?}");
        assert_eq!(t.read("src/a.cpp"), POST_A);
        out
    };
    let said = ran("wp1009", &[]);
    let lines = said.stderr.lines().filter(|line| line.starts_with("slip: ["));
    let lines: Vec<_> = lines.filter(|line| !by_the_clock(line)).collect();
    let steps = [
        ("database", "2 entries"),
        ("map", "2 units"),
        ("reduce", "2 readers"),
        ("judgment", "2 readers"),
        ("judgment, read", "2 readers"),
        ("write", "3 edits"),
    ];
    assert_eq!(lines.len(), 2 * steps.len(), "{lines:#?}");
    for (pair, (step, count)) in lines.chunks(2).zip(steps) {
        assert!(pair[0].starts_with(&format!("slip: [{step}] start")), "{pair:?}");
        assert!(pair[1].starts_with(&format!("slip: [{step}] done: {count}, ")), "{pair:?}");
    }
    let quiet = ran("wp1009-quiet", &["--quiet"]);
    let rest = said.stderr.lines().filter(|line| !line.starts_with("slip: ["));
    assert_eq!(rest.collect::<Vec<_>>(), quiet.stderr.lines().collect::<Vec<_>>());
}
