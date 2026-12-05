//! Section 64's folded counts (`spec/verify.md` §9.4, "Folded counts")
//! against a ground truth: each observer's uncapped cutters and files, made
//! into shards as `verify_job::read_only_cuts_section` makes them (the first
//! 16 cutters in path order, the first 16 files of each list). Every number
//! the text prints must equal the truth where printed exact, and bound it
//! where printed `at least`, `up to` or `maybe more`; every list must be
//! complete for every `mismatch` or stale observer that holds the cutter,
//! including one that dropped it at its 16-cutter cap, and hold nothing
//! from any other observer (a `verified` one is outside the note's scope,
//! whether it listed the cutter or dropped it). From PR #69 re-check c
//! (WP-215, fix round 3): its probes, landed, and the variants of SF1's
//! class (a list printed exact while the cutter's observer count is open);
//! and re-check d (fix round 4): SF2, the lists' scope changing with a
//! `verified` observer's cap, its probes and variants, and stale observers.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{Run, rule, used};
use slip_model::Shard;
use slip_model::json;
use slip_model::keys::KeyKind;
use slip_model::ownership::{ReadOnlyCut, ReadOnlyCuts};
use slip_model::transform::Ownership;
use slip_model::verdict::VerdictKind;
use slip_verify::run::Report;

fn run() -> Run {
    let mut run = Run::new(vec![rule(KeyKind::Namespace, "n", "m")], None);
    let files = Ownership {
        owned: vec![b"/s".to_vec()],
        readonly: vec![],
        rebuilt: vec![b"/b/a".to_vec(), b"/b/c".to_vec()],
    };
    run.declared = run.declared.clone().with_files(Some(files));
    run
}

fn add(r: &mut Report, position: u64, s: &Shard) {
    let main = format!("/m/{:02x}.cc", s.observer.0[0]);
    r.add_at(position, &s.observer, main.as_bytes(), Some(&common::with_named(s)), common::MAP_OK);
    r.directory_at(position, b"/b");
}

fn lines(r: &Report, prefix: &str) -> Vec<String> {
    r.to_text().lines().filter(|l| l.starts_with(prefix)).map(str::to_owned).collect()
}

fn json_of(r: &Report) -> String {
    json::write_compact(&r.to_json()).unwrap()
}

/// xorshift64: a fixed seed gives the same worlds on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// One observer's truth: cutter -> (entered, tainted), uncapped.
type Truth = BTreeMap<Vec<u8>, (BTreeSet<Vec<u8>>, BTreeSet<Vec<u8>>)>;

/// What `verify_job::read_only_cuts_section` makes of a truth.
fn shard_section(t: &Truth) -> Option<ReadOnlyCuts> {
    let mut cuts = Vec::new();
    let mut cuts_more = 0;
    for (file, (e, tn)) in t {
        if cuts.len() >= ReadOnlyCut::CUTS_MAX {
            cuts_more += 1;
            continue;
        }
        let mut entered: Vec<Vec<u8>> = e.iter().cloned().collect();
        let entered_more = entered.len().saturating_sub(ReadOnlyCut::FILES_MAX) as u64;
        entered.truncate(ReadOnlyCut::FILES_MAX);
        let mut tainted: Vec<Vec<u8>> = tn.iter().cloned().collect();
        let tainted_more = tainted.len().saturating_sub(ReadOnlyCut::FILES_MAX) as u64;
        tainted.truncate(ReadOnlyCut::FILES_MAX);
        cuts.push(ReadOnlyCut { file: file.clone(), entered, entered_more, tainted, tainted_more });
    }
    (!cuts.is_empty()).then_some(ReadOnlyCuts { cuts, cuts_more })
}

#[derive(Debug, PartialEq)]
enum Count {
    Exact(u64),
    AtLeast(u64),
    UpTo(u64),
}

fn check(c: &Count, truth: u64, what: &str, ctx: &dyn Fn() -> String) {
    let ok = match *c {
        Count::Exact(n) => n == truth,
        Count::AtLeast(n) => truth >= n,
        Count::UpTo(n) => truth <= n,
    };
    assert!(ok, "{what}: printed {c:?}, truth {truth}\n{}", ctx());
}

/// The shown paths of a list and its tail: `+N more` (exact), `at least N
/// more` or `maybe more` (a bound), or nothing (exact 0).
fn parse_list(s: &str) -> (Vec<String>, Count) {
    let mut shown = Vec::new();
    let mut more = Count::Exact(0);
    for part in s.split(", ") {
        if let Some(n) = part.strip_prefix('+').and_then(|p| p.strip_suffix(" more")) {
            more = Count::Exact(n.parse().unwrap());
        } else if let Some(n) = part.strip_prefix("at least ").and_then(|p| p.strip_suffix(" more"))
        {
            more = Count::AtLeast(n.parse().unwrap());
        } else if part == "maybe more" {
            more = Count::AtLeast(0);
        } else {
            shown.push(part.to_owned());
        }
    }
    (shown, more)
}

/// An observer's state, as its shard makes it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Obs {
    /// `verified`, no stale pair: outside the note's scope.
    V,
    /// `mismatch`.
    M,
    /// `verified` with a stale pair (a direct use of the rule): stale.
    S,
}
use Obs::{M, S, V};

struct World {
    truths: Vec<Truth>,
    /// Per observer, its state.
    kind: Vec<Obs>,
}

impl World {
    /// Whether observer `i` is `mismatch` or stale: in the note's scope.
    fn bad(&self, i: usize) -> bool {
        self.kind[i] != V
    }
}

fn draw(rng: &mut Rng) -> World {
    let n_obs = 1 + rng.below(4) as usize;
    let mut truths = Vec::new();
    let mut kind = Vec::new();
    for _ in 0..n_obs {
        let mut t = Truth::new();
        // Small universes so lists overlap and the caps (16) are hit often.
        let n_cut = rng.below(26);
        let base = rng.below(12);
        for _ in 0..n_cut {
            let c = format!("/v/c{:02}.h", base + rng.below(26)).into_bytes();
            let ne = rng.below(22);
            let nt = if ne == 0 { 1 + rng.below(20) } else { rng.below(20) };
            let e: BTreeSet<Vec<u8>> =
                (0..ne).map(|_| format!("/s/e{:02}.h", rng.below(30)).into_bytes()).collect();
            let tn: BTreeSet<Vec<u8>> =
                (0..nt).map(|_| format!("/s/t{:02}.h", rng.below(30)).into_bytes()).collect();
            t.insert(c, (e, tn));
        }
        truths.push(t);
        kind.push(match rng.below(6) {
            0 => V,
            1 | 2 => S,
            _ => M,
        });
    }
    World { truths, kind }
}

fn report_of(w: &World, order: &[usize]) -> Report {
    let mut base = run();
    base.plan_observers = w.truths.len() as u64;
    let mut r = base.report();
    for &i in order {
        let tag = 0x60 + u8::try_from(i).unwrap();
        let mut s = match w.kind[i] {
            V => base.verified(tag),
            M => base.mismatch(tag),
            S => base.ok(tag, base.verdict(VerdictKind::Verified), &[], &[used(0, 0, 1)]),
        };
        s.read_only_cuts = shard_section(&w.truths[i]);
        s.validate().expect("a valid shard");
        add(&mut r, i as u64, &s);
    }
    r
}

/// Checks every number of the text against the truth. A cutter's lists are
/// checked against the `mismatch` or stale observers whose shard listed it,
/// and with `scope_all` against every `mismatch` or stale observer whose
/// truth holds the cutter (including one that dropped it at its cap); a
/// list left out must then be empty in that truth (completeness). Neither
/// scope holds a `verified` observer (§9.4).
fn check_world(w: &World, scope_all: bool) {
    let r = report_of(w, &(0..w.truths.len()).collect::<Vec<_>>());
    let text = r.to_text();
    let notes: Vec<&str> =
        text.lines().filter(|l| l.starts_with("note: read-only includer")).collect();
    let ctx = || format!("{text}\nkind {:?}\n", w.kind);
    // Per observer, the cutters its shard listed.
    let kept: Vec<BTreeSet<Vec<u8>>> = w
        .truths
        .iter()
        .map(|t| {
            shard_section(t)
                .map_or_else(BTreeSet::new, |s| s.cuts.into_iter().map(|c| c.file).collect())
        })
        .collect();
    let listed = |i: usize, c: &[u8]| -> bool { kept[i].contains(c) };
    let mut named: BTreeSet<Vec<u8>> = BTreeSet::new();
    for &line in &notes {
        if let Some(rest) = line.strip_prefix("note: read-only includer: ") {
            let n = rest.strip_suffix(" more (see the report)").expect(line);
            let count = if let Some(x) = n.strip_prefix("at least ") {
                Count::AtLeast(x.parse().unwrap())
            } else if let Some(x) = n.strip_prefix("up to ") {
                Count::UpTo(x.parse().unwrap())
            } else {
                Count::Exact(n.parse().unwrap())
            };
            // Truth: cutters some affected observer truly has, not named.
            let all: BTreeSet<&Vec<u8>> = (0..w.truths.len())
                .filter(|&i| w.bad(i))
                .flat_map(|i| w.truths[i].keys())
                .collect();
            let unnamed = all.iter().filter(|c| !named.contains(**c)).count() as u64;
            check(&count, unnamed, "more line", &ctx);
            continue;
        }
        let rest = line.strip_prefix("note: read-only includer ").unwrap();
        let (file, rest) = rest.split_once(" made owned").unwrap();
        named.insert(file.as_bytes().to_vec());
        let (_, rest) = rest.split_once("read-only in ").unwrap();
        let (n, rest) = rest.split_once(" observer(s) (").unwrap();
        let obs = if let Some(x) = n.strip_prefix("at least ") {
            Count::AtLeast(x.parse().unwrap())
        } else {
            Count::Exact(n.parse().unwrap())
        };
        let fb = file.as_bytes();
        let true_obs = (0..w.truths.len())
            .filter(|&i| w.bad(i) && w.truths[i].contains_key(fb))
            .count() as u64;
        check(&obs, true_obs, &format!("observers of {file}"), &ctx);
        let inner = rest.split_once(')').unwrap().0;
        let mut seen = [false; 2];
        for part in inner.split("; ").skip(1) {
            let (which, list) = if let Some(l) = part.strip_prefix("entered: ") {
                (0, l)
            } else if let Some(l) = part.strip_prefix("WP-180 tainted: ") {
                (1, l)
            } else {
                panic!("{part}")
            };
            seen[which] = true;
            let (shown, more) = parse_list(list);
            let truth = list_truth(w, fb, which, scope_all, &listed);
            for p in &shown {
                assert!(
                    truth.contains(p.as_bytes()),
                    "list {which} of {file} shows {p}\n{}",
                    ctx()
                );
            }
            let hidden = truth.len() as u64 - shown.len() as u64;
            check(&more, hidden, &format!("list {which} of {file}"), &ctx);
        }
        for (which, seen) in seen.into_iter().enumerate() {
            if !seen && scope_all {
                let truth = list_truth(w, fb, which, scope_all, &listed);
                assert!(
                    truth.is_empty(),
                    "list {which} of {file} left out, truth {truth:?}\n{}",
                    ctx()
                );
            }
        }
    }
}

/// The true files of list `which` (0 `entered`, 1 `tainted`) of cutter `fb`:
/// over the `mismatch` or stale observers whose shard listed it, and with
/// `scope_all` over every `mismatch` or stale observer that holds it.
fn list_truth<'w>(
    w: &'w World,
    fb: &[u8],
    which: usize,
    scope_all: bool,
    listed: &dyn Fn(usize, &[u8]) -> bool,
) -> BTreeSet<&'w [u8]> {
    (0..w.truths.len())
        .filter(|&i| w.bad(i) && (scope_all || listed(i, fb)))
        .filter_map(|i| w.truths[i].get(fb))
        .flat_map(|(e, t)| if which == 0 { e.iter() } else { t.iter() })
        .map(Vec::as_slice)
        .collect()
}

/// Every printed count against random truths, the lists scoped to the
/// `mismatch` or stale observers whose shard listed the cutter.
#[test]
fn read_only_cuts_random_truth_counts_are_exact_or_bounds() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..4000 {
        check_world(&draw(&mut rng), false);
    }
}

/// The same, each list checked complete against every `mismatch` or stale
/// observer holding the cutter, including one that dropped it at its
/// 16-cutter cap (re-check c SF1's class), and holding nothing of a
/// `verified` one (re-check d SF2's class). Stale observers are drawn too.
#[test]
fn read_only_cuts_random_truth_lists_scope_affected() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for _ in 0..4000 {
        check_world(&draw(&mut rng), true);
    }
}

/// Every order of the shards gives the same text and JSON.
#[test]
fn read_only_cuts_random_truth_order_independent() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    for _ in 0..600 {
        every_order(&draw(&mut rng));
    }
}

/// Asserts that every order of `w`'s shards gives the same text and JSON.
fn every_order(w: &World) {
    let n = w.truths.len();
    let mut perms = vec![vec![]];
    for _ in 0..n {
        perms = perms
            .into_iter()
            .flat_map(|p: Vec<usize>| {
                (0..n)
                    .filter(|x| !p.contains(x))
                    .map(|x| {
                        let mut q = p.clone();
                        q.push(x);
                        q
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    let r0 = report_of(w, &perms[0]);
    let (t0, j0) = (r0.to_text(), json_of(&r0));
    for o in &perms[1..] {
        let r = report_of(w, o);
        assert_eq!(r.to_text(), t0, "order {o:?}");
        assert_eq!(json_of(&r), j0, "order {o:?}");
    }
}

/// A truth of `n` cutters `/v/cNN.h` from `from`, each entering `/s/e00.h`.
fn plain(from: usize, n: usize) -> Truth {
    (from..from + n)
        .map(|i| {
            let e = BTreeSet::from([b"/s/e00.h".to_vec()]);
            (format!("/v/c{i:02}.h").into_bytes(), (e, BTreeSet::new()))
        })
        .collect()
}

fn files(prefix: &str, range: std::ops::Range<usize>) -> BTreeSet<Vec<u8>> {
    range.map(|j| format!("/s/{prefix}{j:02}.h").into_bytes()).collect()
}

/// The `/v/c16.h` note's text between `observer(s) (` and `); this cut`.
fn c16(w: &World) -> String {
    let r = report_of(w, &(0..w.truths.len()).collect::<Vec<_>>());
    let notes = lines(&r, "note: read-only includer /v/c16.h");
    assert_eq!(notes.len(), 1, "{}", r.to_text());
    let (head, rest) = notes[0].split_once(" observer(s) (").unwrap();
    let count = head.rsplit_once("read-only in ").unwrap().1;
    format!("{count}: {}", rest.split_once("); this cut").unwrap().0)
}

/// Re-check c SF1: observer 0 (mismatch) has c00..c16, keeps c00..c15 and
/// drops c16, through which it entered e00 and e05; observer 1 lists c16
/// with e00..e04. The observer count is `at least 1`, so the `entered`
/// list cannot be exact: the truth is 6 files, 2 past the 4 shown, and only
/// the 5 known give a bound (`at least 1 more`); the `tainted` list, empty
/// in what is known, reads `maybe more`.
#[test]
fn read_only_cuts_lists_are_bounds_while_the_observer_count_is_open() {
    let mut t0 = plain(0, 17);
    t0.get_mut(b"/v/c16.h".as_slice()).unwrap().0.insert(b"/s/e05.h".to_vec());
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..5), BTreeSet::new()))].into();
    let w = World { truths: vec![t0, t1], kind: vec![M, M] };
    assert_eq!(
        c16(&w),
        "at least 1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, at least \
         1 more; WP-180 tainted: maybe more"
    );
    check_world(&w, true);
}

/// Variants of SF1's class (fix round 3), each pinned and checked against
/// its truth under the "all observers" scope.
#[test]
fn read_only_cuts_open_observer_count_variants() {
    // The dropped cutter carries only tainted files; the listed one only
    // entered: neither list is exact, and the empty one is not left out.
    let mut t0 = plain(0, 16);
    t0.insert(b"/v/c16.h".to_vec(), (BTreeSet::new(), files("t", 0..1)));
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..1), BTreeSet::new()))].into();
    let w = World { truths: vec![t0.clone(), t1.clone()], kind: vec![M, M] };
    assert_eq!(
        c16(&w),
        "at least 1: first /m/61.cc; entered: /s/e00.h, maybe more; WP-180 tainted: maybe more"
    );
    check_world(&w, true);

    // Two droppers (observers 0 and 2), observer 1 lists c16 with six files:
    // at least 2 more from what is known, however much the droppers hold.
    let mut t2 = plain(0, 18);
    t2.get_mut(b"/v/c16.h".as_slice()).unwrap().0.extend(files("e", 20..25));
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..6), BTreeSet::new()))].into();
    let w = World { truths: vec![t0.clone(), t1, t2], kind: vec![M, M, M] };
    assert_eq!(
        c16(&w),
        "at least 1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, at least \
         2 more; WP-180 tainted: maybe more"
    );
    check_world(&w, true);

    // The dropper is verified, not affected: it is outside the note's scope
    // (§9.4: the counts and the lists cover only `mismatch` or stale
    // observers, and since fix round 4 the lists fold only their shards),
    // so the count and the lists stay exact, and its `t00` is rightly not
    // in a `tainted` list.
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..5), BTreeSet::new()))].into();
    let w = World { truths: vec![t0.clone(), t1.clone()], kind: vec![V, M] };
    assert_eq!(
        c16(&w),
        "1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +1 more"
    );
    check_world(&w, true);

    // Cutter cap at exactly 16: observer 0 dropped nothing, so it cannot hold
    // c16 unseen; the count and the lists are exact.
    let w = World { truths: vec![plain(0, 16), t1.clone()], kind: vec![M, M] };
    assert_eq!(
        c16(&w),
        "1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +1 more"
    );
    check_world(&w, true);

    // Cutter cap at 17, with a listed list of exactly 16 files (kept whole,
    // `entered_more` 0) and of 17 (16 kept, 1 omitted): bounds 12 and 13.
    for (n, more) in [(16, 12), (17, 13)] {
        let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..n), BTreeSet::new()))].into();
        let w = World { truths: vec![plain(0, 17), t1], kind: vec![M, M] };
        assert_eq!(
            c16(&w),
            format!(
                "at least 1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, \
                 at least {more} more; WP-180 tainted: maybe more"
            )
        );
        check_world(&w, true);
    }

    // The same lists under an exact count (cap at exactly 16): `+12 more`
    // when nothing was omitted, a bound when one file was.
    for (n, tail) in [(16, "+12 more"), (17, "at least 13 more")] {
        let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..n), BTreeSet::new()))].into();
        let w = World { truths: vec![plain(0, 16), t1], kind: vec![M, M] };
        assert_eq!(
            c16(&w),
            format!("1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, {tail}")
        );
        check_world(&w, true);
    }
}

/// The `/v/c16.h` note as [`c16`] gives it, after checking it against its
/// truth (both scopes) and every order of the shards.
fn c16_checked(w: &World) -> String {
    check_world(w, false);
    check_world(w, true);
    every_order(w);
    c16(w)
}

/// The JSON object of cutter `/v/c16.h` (`agreement.read_only_cuts.cuts`).
fn c16_json(w: &World) -> String {
    let j = json_of(&report_of(w, &(0..w.truths.len()).collect::<Vec<_>>()));
    let at = j.find(r#"{"file":"/v/c16.h""#).expect("c16 in the JSON");
    let end = at + j[at..].find('}').unwrap();
    j[at..=end].to_owned()
}

/// Re-check d SF2 (a), `zzd_verified_dropper_list_exact`: a `verified`
/// observer drops c16 at its cap (it entered e05 through it); the
/// `mismatch` observer lists c16 with e00..e04. The verified observer is
/// outside the note's scope, so `+1 more` is exact over that scope.
#[test]
fn read_only_cuts_verified_dropper_list_exact() {
    let mut t0 = plain(0, 17);
    t0.get_mut(b"/v/c16.h".as_slice()).unwrap().0.insert(b"/s/e05.h".to_vec());
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..5), BTreeSet::new()))].into();
    let w = World { truths: vec![t0, t1], kind: vec![V, M] };
    assert_eq!(
        c16_checked(&w),
        "1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +1 more"
    );
}

/// Re-check d SF2 (b), `zzd_verified_lister_files_shown`: a `verified`
/// observer lists c16 with e10..e14 and the `mismatch` one with e00. The
/// note's list folds only the `mismatch` or stale shards, so it shows e00
/// alone; whether a verified observer's files are in the note no longer
/// depends on its cap. The JSON keeps the union over every lister.
#[test]
fn read_only_cuts_verified_lister_files_not_shown() {
    let t0: Truth = [(b"/v/c16.h".to_vec(), (files("e", 10..15), BTreeSet::new()))].into();
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..1), BTreeSet::new()))].into();
    let w = World { truths: vec![t0, t1], kind: vec![V, M] };
    assert_eq!(c16_checked(&w), "1: first /m/61.cc; entered: /s/e00.h");
    assert_eq!(
        c16_json(&w),
        r#"{"file":"/v/c16.h","entered":["/s/e00.h","/s/e10.h","/s/e11.h","/s/e12.h","/s/e13.h","/s/e14.h"],"entered_more":0,"tainted":[],"tainted_more":0,"observers":2,"affected_observers":1,"first":"/m/61.cc"}"#
    );
}

/// Re-check d's stale probe, `zzd_stale_dropper_opens_count`: a stale
/// observer (verified verdict, a stale pair) that dropped c16 opens the
/// count and the lists as a `mismatch` one does.
#[test]
fn read_only_cuts_stale_dropper_opens_count() {
    let mut t0 = plain(0, 17);
    t0.get_mut(b"/v/c16.h".as_slice()).unwrap().0.insert(b"/s/e05.h".to_vec());
    let t1: Truth = [(b"/v/c16.h".to_vec(), (files("e", 0..5), BTreeSet::new()))].into();
    let w = World { truths: vec![t0, t1], kind: vec![S, M] };
    assert_eq!(
        c16_checked(&w),
        "at least 1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, at least \
         1 more; WP-180 tainted: maybe more"
    );
}

/// Re-check d's stale probe, `zzd_random_truth_theirs_scope_with_stale`:
/// random worlds with many stale observers, every count and list checked
/// under both scopes (the landed checker draws stale observers too; this
/// seed and mix draw more of them).
#[test]
fn read_only_cuts_random_truth_with_stale() {
    let mut rng = Rng(0x0bad_cafe_f00d_1234);
    for _ in 0..2000 {
        let mut w = draw(&mut rng);
        for k in &mut w.kind {
            if *k == M && rng.below(2) == 0 {
                *k = S;
            }
        }
        check_world(&w, false);
        check_world(&w, true);
    }
}

/// Variants of SF2's class (fix round 4: which observers a folded list
/// covers must not change with a cap), each pinned, checked against its
/// truth under both scopes and in every shard order.
#[test]
fn read_only_cuts_list_scope_variants() {
    let c16e = |r: std::ops::Range<usize>| -> Truth {
        [(b"/v/c16.h".to_vec(), (files("e", r), BTreeSet::new()))].into()
    };
    // A verified lister holding only tainted files: no tainted list.
    let t0: Truth = [(b"/v/c16.h".to_vec(), (BTreeSet::new(), files("t", 0..3)))].into();
    let w = World { truths: vec![t0, c16e(0..1)], kind: vec![V, M] };
    assert_eq!(c16_checked(&w), "1: first /m/61.cc; entered: /s/e00.h");

    // A verified observer holding c16 with e05 and t05, at a cutter cap of
    // exactly 16 (it lists c16) and of 17 (it drops c16): the note is the
    // same either way, since its files are outside the scope.
    for n in [16, 17] {
        let mut t0 = plain(17 - n, n);
        let c = t0.get_mut(b"/v/c16.h".as_slice()).unwrap();
        c.0.insert(b"/s/e05.h".to_vec());
        c.1.insert(b"/s/t05.h".to_vec());
        let w = World { truths: vec![t0, c16e(0..5)], kind: vec![V, M] };
        assert_eq!(
            c16_checked(&w),
            "1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +1 more",
            "verified, cap {n}"
        );
    }

    // A stale observer the same way: at 16 it lists c16 (two observers,
    // exact, its e05 shown in the count); at 17 it drops c16 (open).
    let mut t0 = plain(1, 16);
    t0.get_mut(b"/v/c16.h".as_slice()).unwrap().0.insert(b"/s/e05.h".to_vec());
    let w = World { truths: vec![t0, c16e(0..5)], kind: vec![S, M] };
    assert_eq!(
        c16_checked(&w),
        "2: first /m/60.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +2 more"
    );
    let mut t0 = plain(0, 17);
    t0.get_mut(b"/v/c16.h".as_slice()).unwrap().0.insert(b"/s/e05.h".to_vec());
    let w = World { truths: vec![t0, c16e(0..5)], kind: vec![S, M] };
    assert_eq!(
        c16_checked(&w),
        "at least 1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, at least \
         1 more; WP-180 tainted: maybe more"
    );

    // A stale dropper next to a verified one: only the stale one opens the
    // count; the verified one's e06 is in no list.
    let mut t0 = plain(0, 17);
    t0.get_mut(b"/v/c16.h".as_slice()).unwrap().0.insert(b"/s/e06.h".to_vec());
    let w = World { truths: vec![t0, plain(0, 17), c16e(0..5)], kind: vec![V, S, M] };
    assert_eq!(
        c16_checked(&w),
        "at least 1: first /m/62.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, at least \
         1 more; WP-180 tainted: maybe more"
    );
    // The same, the verified one alone a dropper: exact.
    let w = World { truths: vec![plain(0, 17), plain(1, 16), c16e(0..5)], kind: vec![V, S, M] };
    assert_eq!(
        c16_checked(&w),
        "2: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +1 more"
    );

    // A stale lister and a verified lister next to a mismatch one: the
    // stale one's files are listed, the verified one's are not.
    let w = World { truths: vec![c16e(10..15), c16e(20..21), c16e(0..1)], kind: vec![S, V, M] };
    assert_eq!(
        c16_checked(&w),
        "2: first /m/60.cc; entered: /s/e00.h, /s/e10.h, /s/e11.h, /s/e12.h, +2 more"
    );
    // A verified lister that omitted files past its 16: its `entered_more`
    // is not the list's either (the list stays exact).
    let w = World { truths: vec![c16e(0..20), c16e(0..5)], kind: vec![V, M] };
    assert_eq!(
        c16_checked(&w),
        "1: first /m/61.cc; entered: /s/e00.h, /s/e01.h, /s/e02.h, /s/e03.h, +1 more"
    );
}
