//! Guard R2 of a verify job (`spec/verify.md` §5.3): the digests of the pre-image that
//! the job parsed are those of the map shard. Where they are not, the reason of the
//! verdict keeps which of them differ (`spec/landed/migrate/WP-1072.md`). The judge of a
//! migration runs such a job again ([`asks`]), and the job writes what it had in place of
//! the map's ([`odd`], `spec/landed/migrate/WP-1119.md`).
use slip_digest::{Detail, Input, Options, trace::trace};
use slip_model::digests::{Digests, Group, GroupClass, GroupSum, tu_digest};
use slip_model::text_escape::escape;
use slip_model::verdict::VerdictKind;
use slip_model::{Digest, Shard};
use slip_refactor::relocate::harness::require_harness_gate;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

/// How many of the digests that differ a reason has.
const LISTED: usize = 8;

/// For the tests of what reads a verdict: with `SLIP_HARNESS=1`, R2 fails for the unit
/// whose main path ends with the components that this variable has. Without that it does
/// nothing.
pub(super) const FAIL_ENV: &str = "SLIP_HARNESS_FAIL_R2";
/// With it, R2 fails so only for as many attempts at the unit as this variable says.
const FIRST_ENV: &str = "SLIP_HARNESS_FAIL_R2_FIRST";

/// How the reason of R2 begins.
const SAYS: &str = "pre-image: its digests are not those of the map shard (first: ";
/// How many bytes a file of evidence has at most.
const EVIDENCE_MAX: usize = 1 << 20;
/// How the name of such a file begins.
pub(crate) const EVIDENCE: &str = "source-digest.";

/// The digest that R2 names, if `shard` has no verdict because of R2 and of nothing else.
pub(crate) fn asks(shard: &Shard) -> Option<String> {
    let verdict = shard.verdict.as_ref().filter(|v| v.kind == VerdictKind::Unverifiable)?;
    let (name, _) = verdict.reason.strip_prefix(SAYS)?.lines().next()?.rsplit_once("; ")?;
    Some(name.to_owned())
}

/// The file in `dir` of what attempt `k` at the reader had in place of the map's digests.
fn evidence(dir: &Path, reader: Digest, k: u64) -> PathBuf {
    dir.join(format!("{EVIDENCE}{reader}.{k}.txt"))
}

/// How many attempts at the reader have left their evidence in `dir`.
pub(super) fn before(dir: Option<&Path>, reader: Digest) -> u64 {
    let Some(dir) = dir else { return 0 };
    let mut k = 0;
    while evidence(dir, reader, k + 1).exists() {
        k += 1;
    }
    k
}

/// Keep `odd` in `dir`, and whether its parse was `kept` by an earlier judgment. If that
/// fails, the reader has its verdict all the same.
pub(super) fn keep(dir: Option<&Path>, reader: Digest, odd: &str, kept: bool) {
    let Some(dir) = dir else { return };
    let parse = if kept { "kept by an earlier judgment" } else { "of this job" };
    let odd = format!("the parse is {parse}\n{odd}");
    let path = evidence(dir, reader, before(Some(dir), reader) + 1);
    let _ = fs::File::create_new(path).and_then(|mut file| file.write_all(odd.as_bytes()));
}

/// Move the evidence of a judgment from `from` to `to`, where no file is replaced: a
/// reader of a later judgment gets a name with one number more.
pub(crate) fn gather(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(from)? {
        let name = entry?.file_name();
        let Some(stem) = name.to_str().filter(|n| n.starts_with(EVIDENCE)) else { continue };
        let (stem, text) = (stem.trim_end_matches(".txt"), fs::read(from.join(&name))?);
        for n in 1_u64.. {
            let more = if n == 1 { String::new() } else { format!(".{n}") };
            match fs::File::create_new(to.join(format!("{stem}{more}.txt"))) {
                Ok(mut file) => {
                    file.write_all(&text)?;
                    break;
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

/// What the groups of this parse that differ from the map's are made of, or None if none
/// differs: a line for each unit, and after all of them one with the bytes that were
/// hashed for it. `parsed` has the units of these groups. The parse is walked once more for the
/// names and the bytes, and a unit that the two walks digest differently is marked.
pub(super) fn odd(
    stored: Option<&Digests>,
    parsed: &Digests,
    (input, main): (&Input<'_>, &[u8]),
    options: &Options<'_>,
) -> Option<String> {
    let reason = differ(stored, parsed)?;
    let sums: Vec<GroupSum> =
        stored.map_or(&[][..], |d| &d.groups).iter().map(Group::sum).collect();
    let odd: Vec<_> = parsed.groups.iter().filter(|g| !sums.contains(&g.sum())).collect();
    let units = || odd.iter().flat_map(|g| g.units.iter().flatten().map(move |unit| (*g, unit)));
    let mut keys: Vec<_> = units().map(|(_, unit)| unit.key).collect();
    keys.sort_unstable();
    keys.dedup();
    let again = trace(input, &Options { detail: Detail::All, names: true, ..*options }, &keys);
    let second: BTreeMap<_, _> =
        again.output.digests.groups.iter().map(|g| ((g.class, &g.file), g)).collect();
    let mut lines = vec![format!("reader {}", escape(main))];
    lines.extend(reason.lines().map(str::to_owned));
    for group in &odd {
        let name = name(group.class, &group.file);
        let twice = second.get(&(group.class, &group.file));
        let said = match twice {
            Some(twice) if twice.sum() == group.sum() => "the same".to_owned(),
            twice => twice.map_or("none".to_owned(), |g| g.digest.to_string()),
        };
        lines.push(format!("group {name}: a second walk of this parse gives {said}"));
        let same: BTreeSet<_> = twice
            .iter()
            .flat_map(|g| g.units.iter().flatten())
            .map(|unit| (unit.key, unit.digest, unit.flags))
            .collect();
        for unit in group.units.iter().flatten() {
            let names = &again.output.names;
            let called = names.binary_search_by_key(&unit.key, |(key, _)| *key);
            let called = called.map_or("", |at| &names[at].1);
            let (key, digest, flags) = (unit.key, unit.digest, unit.flags);
            let same = same.contains(&(key, digest, flags));
            let other = if same { "" } else { " (not in the second walk)" };
            lines.push(format!("unit {key} {digest} {flags} {}{other}", escape(called.as_bytes())));
        }
    }
    let traces: BTreeMap<_, _> = again.traces.iter().map(|t| ((t.key, t.digest), t)).collect();
    for (_, unit) in units() {
        let at = traces.get(&(unit.key, unit.digest));
        let mut line = format!("bytes {} ", unit.key);
        match at {
            Some(trace) => {
                for b in &trace.stream {
                    let _ = write!(line, "{b:02x}");
                }
            }
            None => line.push_str("not written the same a second time"),
        }
        lines.push(line);
    }
    Some(bounded(&lines))
}

/// The lines that [`EVIDENCE_MAX`] bytes have room for, and how many it has not.
fn bounded(lines: &[String]) -> String {
    let mut out = String::new();
    for (at, line) in lines.iter().enumerate() {
        if out.len() + line.len() + 128 > EVIDENCE_MAX {
            let _ = writeln!(out, "{} more line(s) have no room here", lines.len() - at);
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// If [`FAIL_ENV`] names the unit `main`, `stored` is no more what a parse gives. `before`
/// attempts at it have failed already.
pub(super) fn spoil(stored: Option<&mut Digests>, main: &[u8], before: u64) {
    let named = std::env::var_os(FAIL_ENV);
    let fails = named.is_some()
        && fails(require_harness_gate().is_ok(), named.as_deref(), main)
        && std::env::var(FIRST_ENV).map_or(true, |k| k.parse().is_ok_and(|k: u64| before < k));
    let Some(digests) = stored.filter(|_| fails) else { return };
    if let Some(group) = digests.groups.first_mut() {
        group.digest = Digest([0; 32]);
        digests.tu = tu_digest(&digests.groups);
    }
}

/// The reason of R2, or None if `parsed` has what the map shard `stored` has. The unit
/// lists are not compared. Its first line is the sentence, and each line after it has one
/// digest that differs: its name, that of the map shard, and that of the job.
pub(super) fn differ(stored: Option<&Digests>, parsed: &Digests) -> Option<String> {
    let rows = rows(stored, parsed);
    let first = rows.first()?;
    let mut out = format!("{SAYS}{}; {} differ)", first[0], rows.len());
    for [name, map, job] in rows.iter().take(LISTED) {
        let _ = write!(out, "\n{name}: {map} in the map shard, {job} in this job");
    }
    Some(out)
}

/// Whether [`FAIL_ENV`], which is `named`, names the unit `main`.
fn fails(harness: bool, named: Option<&OsStr>, main: &[u8]) -> bool {
    let named = named.filter(|named| harness && !named.is_empty());
    named.is_some_and(|named| Path::new(OsStr::from_bytes(main)).ends_with(named))
}

/// What differs, in the order of the groups: by class, then by file. What no group shows
/// comes after them, and is there only if they are all equal.
fn rows(stored: Option<&Digests>, parsed: &Digests) -> Vec<[String; 3]> {
    type Sides<'a> = BTreeMap<(GroupClass, &'a [u8]), [Option<&'a Group>; 2]>;
    let mut groups = Sides::new();
    let sides = [stored.map_or(&[][..], |d| &d.groups), &parsed.groups];
    for (side, of) in sides.into_iter().enumerate() {
        for group in of {
            groups.entry((group.class, &group.file)).or_default()[side] = Some(group);
        }
    }
    let value = |g: Option<&Group>| {
        g.map_or_else(
            || "none".to_owned(),
            |g| format!("{} ({} units, {} indeterminate)", g.digest, g.count, g.indeterminate),
        )
    };
    let same = |[a, b]: &[Option<&Group>; 2]| {
        let of = |g: &Group| (g.count, g.indeterminate, g.digest);
        a.map(of) == b.map(of)
    };
    let mut out: Vec<_> = groups
        .iter()
        .filter(|(_, sides)| !same(sides))
        .map(|(&(class, file), &[map, job])| [name(class, file), value(map), value(job)])
        .collect();
    if out.is_empty() {
        let mut add = |name: &str, map: Option<String>, job: String| {
            if map.as_ref() != Some(&job) {
                out.push([name.to_owned(), map.unwrap_or_else(|| "none".to_owned()), job]);
            }
        };
        add("the scheme", stored.map(|d| d.scheme.to_string()), parsed.scheme.to_string());
        add("the sum of the groups", stored.map(|d| d.tu.to_string()), parsed.tu.to_string());
        if stored.is_some_and(|d| d.alt != parsed.alt) {
            let sum = |d: &Digests| {
                d.alt.as_ref().map_or_else(
                    || "none".to_owned(),
                    |alt| format!("{} ({} alternates)", alt.tu, alt.alternates.len()),
                )
            };
            out.push([
                "the alternates".to_owned(),
                stored.map_or_else(String::new, sum),
                sum(parsed),
            ]);
        }
    }
    out
}

fn name(class: GroupClass, file: &[u8]) -> String {
    let class = match class {
        GroupClass::Declared => "declared",
        GroupClass::Derived => "derived",
        GroupClass::Tu => return "tu".to_owned(),
    };
    if file.is_empty() {
        return format!("{class}, no file");
    }
    // A reason has one line for each digest.
    format!("{class} {}", crate::image::show_path(file).replace('\n', "\\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;

    /// WP-1119: R2's reason asks for another attempt, with the digest that it names, and
    /// no other verdict does.
    #[test]
    fn wp1119_only_the_reason_of_r2_asks() {
        let golden = include_bytes!("../../../slip_model/tests/golden/shard.json");
        let mut shard = Shard::from_json(&slip_model::json::parse(golden).unwrap()).unwrap();
        let mut asked = |reason: &str| {
            let zero = Digest([0; 32]);
            shard.verdict = Some(slip_verify::compare::unverifiable(reason, zero, zero));
            asks(&shard)
        };
        let of = |file: &str| digests(vec![group(GroupClass::Declared, file, 1)]);
        let reason = differ(Some(&of("/a; b.h")), &digests(vec![])).unwrap();
        assert_eq!(asked(&reason).as_deref(), Some("declared /a; b.h"));
        assert_eq!(asked("pre-image: no map shard"), None);
        assert_eq!(asked("post-image: changed during the job"), None);
        shard.verdict.as_mut().unwrap().reason = reason;
        shard.verdict.as_mut().unwrap().kind = VerdictKind::Mismatch;
        assert_eq!(asks(&shard), None);
        shard.verdict = None;
        assert_eq!(asks(&shard), None);
    }

    /// WP-1119: the attempts of a reader count up, and a later judgment replaces no file.
    #[test]
    fn wp1119_no_evidence_is_replaced() {
        let root = Scratch::in_test_root_or_temp("r2-evidence").unwrap();
        let [to, one, two] = ["to", "one", "two"].map(|dir| root.as_ref().join(dir));
        let (reader, other) = (Digest([1; 32]), Digest([2; 32]));
        for (dir, text) in [(&to, None), (&one, Some("a\n")), (&two, Some("b\n"))] {
            fs::create_dir(dir).unwrap();
            for k in 0..text.map_or(0, |_| 2) {
                assert_eq!(before(Some(dir), reader), k);
                keep(Some(dir), reader, text.unwrap(), k == 1);
            }
            assert_eq!(before(Some(dir), other), 0);
            fs::write(dir.join("another"), "").unwrap();
        }
        gather(&one, &to).unwrap();
        gather(&two, &to).unwrap();
        let read = |end: &str| fs::read_to_string(to.join(format!("source-digest.{reader}.{end}")));
        let (live, kept) = ("the parse is of this job", "the parse is kept by an earlier judgment");
        assert_eq!(read("1.txt").unwrap(), format!("{live}\na\n"));
        assert_eq!(read("2.txt").unwrap(), format!("{kept}\na\n"));
        assert_eq!(read("1.2.txt").unwrap(), format!("{live}\nb\n"));
        assert_eq!(read("2.2.txt").unwrap(), format!("{kept}\nb\n"));
        assert_eq!(fs::read_dir(&to).unwrap().count(), 5);
        assert_eq!(before(None, reader), 0);
    }

    /// WP-1119: the evidence has whole lines, and says how many it has not.
    #[test]
    fn wp1119_the_evidence_has_a_bound() {
        let lines = vec!["x".repeat(99); 20_000];
        let text = bounded(&lines);
        assert!(text.len() <= EVIDENCE_MAX);
        let (whole, last) = text.trim_end().rsplit_once('\n').unwrap();
        let kept = whole.lines().count();
        assert!(whole.lines().all(|line| line.len() == 99));
        assert_eq!(last, format!("{} more line(s) have no room here", 20_000 - kept));
        assert_eq!(bounded(&lines[..2]).lines().count(), 2);
    }

    fn group(class: GroupClass, file: &str, digest: u8) -> Group {
        let (file, digest) = (file.as_bytes().to_vec(), Digest([digest; 32]));
        Group { class, file, count: 2, indeterminate: 0, digest, units: None }
    }

    fn digests(groups: Vec<Group>) -> Digests {
        let tu = tu_digest(&groups);
        Digests { scheme: slip_model::digests::SCHEME, tu, groups, alt: None }
    }

    /// WP-1072, `spec/verify.md` §5.3 R2: the names of the groups that differ, in the order
    /// of class and file whatever the values are, with both values and their number.
    #[test]
    fn wp1072_the_reason_names_each_group_that_differs() {
        use GroupClass::{Declared, Derived, Tu};
        let of = |a, b| {
            digests(vec![
                group(Declared, "/a.h", a),
                group(Declared, "/b.h", 1),
                group(Derived, "/a.h", b),
                group(Tu, "", 1),
            ])
        };
        let two = |a, b| {
            let reason = differ(Some(&of(1, 2)), &of(a, b)).unwrap();
            let lines: Vec<_> = reason.lines().map(str::to_owned).collect();
            assert_eq!(
                lines[0],
                "pre-image: its digests are not those of the map shard \
                 (first: declared /a.h; 2 differ)"
            );
            let row = |name: &str, map: u8, job: u8| {
                let [map, job] = [map, job].map(|n| Digest([n; 32]));
                format!(
                    "{name}: {map} (2 units, 0 indeterminate) in the map shard, \
                     {job} (2 units, 0 indeterminate) in this job"
                )
            };
            let want = [row("declared /a.h", 1, a), row("derived /a.h", 2, b)];
            assert_eq!(lines[1..], want);
        };
        two(9, 3);
        two(3, 9);
        assert_eq!(differ(Some(&of(1, 2)), &of(1, 2)), None);
        // The unit lists are detail that only one side has.
        let mut listed = of(1, 2);
        listed.groups[0].units = Some(vec![]);
        assert_eq!(differ(Some(&of(1, 2)), &listed), None);
    }

    /// WP-1072: a group that one side does not have, and a difference that no group has.
    #[test]
    fn wp1072_a_missing_group_and_another_sum_differ() {
        let both = [("/a.h", 1), ("/b.h", 1)].map(|(f, d)| group(GroupClass::Declared, f, d));
        let (all, less) = (digests(both.to_vec()), digests(both[1..].to_vec()));
        let reason = differ(Some(&less), &all).unwrap();
        assert!(reason.contains("(first: declared /a.h; 1 differ)\ndeclared /a.h: none in"));
        assert!(differ(None, &all).unwrap().contains("declared /a.h; 2 differ)"));
        let mut other = all.clone();
        other.tu = Digest([7; 32]);
        let reason = differ(Some(&all), &other).unwrap();
        assert!(reason.contains("(first: the sum of the groups; 1 differ)"), "{reason}");
    }

    /// WP-1072: the reason has the first eight, and counts all.
    #[test]
    fn wp1072_the_reason_has_eight_groups_at_most() {
        let of = |n: usize, digest| {
            let groups = (0..n).map(|i| group(GroupClass::Declared, &format!("/{i:02}.h"), digest));
            digests(groups.collect())
        };
        for (n, listed) in [(8, 8), (9, 8), (30, 8), (7, 7)] {
            let reason = differ(Some(&of(n, 1)), &of(n, 2)).unwrap();
            let lines: Vec<_> = reason.lines().collect();
            assert!(lines[0].ends_with(&format!("(first: declared /00.h; {n} differ)")));
            assert_eq!(lines.len(), 1 + listed);
            assert!(lines[listed].starts_with(&format!("declared /{:02}.h: ", listed - 1)));
        }
    }

    /// WP-1072: the switch does nothing without `SLIP_HARNESS=1`, and names one unit.
    #[test]
    fn wp1072_the_switch_is_inert_without_the_harness() {
        let named = |harness, name: &str| fails(harness, Some(OsStr::new(name)), b"/src/c.cpp");
        assert!(named(true, "c.cpp") && named(true, "src/c.cpp") && named(true, "/src/c.cpp"));
        assert!(!named(false, "c.cpp") && !named(false, "/src/c.cpp"));
        assert!(!named(true, "") && !named(true, ".cpp") && !named(true, "b.cpp"));
        assert!(!fails(true, None, b"/src/c.cpp"));
    }
}
