//! Guard R2 of a verify job (`spec/verify.md` §5.3): the digests of the pre-image that
//! the job parsed are those of the map shard. Where they are not, the reason of the
//! verdict keeps which of them differ (`spec/landed/migrate/WP-1072.md`).
use slip_model::Digest;
use slip_model::digests::{Digests, Group, GroupClass, tu_digest};
use slip_refactor::relocate::harness::require_harness_gate;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt as _;

/// How many of the digests that differ a reason has.
const LISTED: usize = 8;

/// For the tests of what reads a verdict: with `SLIP_HARNESS=1`, R2 fails for the unit
/// whose main path ends with the components that this variable has. Without that it does
/// nothing.
pub(super) const FAIL_ENV: &str = "SLIP_HARNESS_FAIL_R2";

/// If [`FAIL_ENV`] names the unit `main`, `stored` is no more what a parse gives.
pub(super) fn spoil(stored: Option<&mut Digests>, main: &[u8]) {
    let named = std::env::var_os(FAIL_ENV);
    let fails = named.is_some() && fails(require_harness_gate().is_ok(), named.as_deref(), main);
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
    let mut out = format!(
        "pre-image: its digests are not those of the map shard (first: {}; {} differ)",
        first[0],
        rows.len()
    );
    for [name, map, job] in rows.iter().take(LISTED) {
        let _ = write!(out, "\n{name}: {map} in the map shard, {job} in this job");
    }
    Some(out)
}

/// Whether [`FAIL_ENV`], which is `named`, names the unit `main`.
fn fails(harness: bool, named: Option<&OsStr>, main: &[u8]) -> bool {
    let named = named.filter(|named| harness && !named.is_empty());
    named.is_some_and(|named| std::path::Path::new(OsStr::from_bytes(main)).ends_with(named))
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
