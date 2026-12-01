//! An independent random-truth checker (landed from PR #69 re-check e,
//! which killed the feed mutants G1-G4 with it; fix round 5)
//! for section 64's text and JSON (`spec/verify.md` §9.3–§9.4), written
//! from the spec's text alone.
//!
//! Observers are `verified`, `mismatch`, stale (verified verdict plus a
//! stale pair), stale `mismatch`, `mismatch` through `--strict-names`
//! (a verified verdict with a names note), and `unverifiable` with a
//! direct use (never stale). Counts of cutters and of files are drawn
//! around the cap (15, 16, 17). Every printed number is checked against
//! the spec's formula AND against the uncapped truth (exact, or a bound in
//! the stated direction), and every shard order gives the same report.

#![allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "the checker mirrors the spec's formula letters (n, s, l, h, k, m) and lists each line's rule together"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{Rng, Run, rule, used};
use slip_model::Shard;
use slip_model::json::{self, Value};
use slip_model::keys::KeyKind;
use slip_model::names::{NameNote, Names, NamesEntry};
use slip_model::ownership::{ReadOnlyCut, ReadOnlyCuts};
use slip_model::transform::Ownership;
use slip_verify::run::Report;

type Files = BTreeSet<Vec<u8>>;
/// One observer's uncapped truth: cutter -> (entered, tainted).
type Truth = BTreeMap<Vec<u8>, (Files, Files)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Verified,
    Mismatch,
    Stale,
    StaleMismatch,
    /// Verified verdict with a names note: `mismatch` under `--strict-names`.
    Noted,
    Unverifiable,
    /// Verified with a `via`-only use: rule used, not stale.
    UsedVia,
    /// Verified with a `kept_via`-only use: stale.
    StaleKept,
}

struct World {
    truths: Vec<Truth>,
    kinds: Vec<Kind>,
    strict: bool,
}

impl World {
    fn affected(&self, i: usize) -> bool {
        match self.kinds[i] {
            Kind::Mismatch | Kind::Stale | Kind::StaleMismatch | Kind::StaleKept => true,
            Kind::Noted => self.strict,
            Kind::Verified | Kind::Unverifiable | Kind::UsedVia => false,
        }
    }
}

fn main_of(i: usize) -> String {
    // Path order opposite to plan order: `first` is by plan position.
    format!("/m/{:02}.cc", 90 - i)
}

fn section_of(t: &Truth) -> Option<ReadOnlyCuts> {
    let mut cuts = Vec::new();
    let mut cuts_more = 0;
    for (file, (e, tn)) in t {
        if cuts.len() == ReadOnlyCut::CUTS_MAX {
            cuts_more += 1;
            continue;
        }
        let e: Vec<Vec<u8>> = e.iter().cloned().collect();
        let tn: Vec<Vec<u8>> = tn.iter().cloned().collect();
        let k = ReadOnlyCut::FILES_MAX;
        cuts.push(ReadOnlyCut {
            file: file.clone(),
            entered: e.iter().take(k).cloned().collect(),
            entered_more: e.len().saturating_sub(k) as u64,
            tainted: tn.iter().take(k).cloned().collect(),
            tainted_more: tn.len().saturating_sub(k) as u64,
        });
    }
    (!cuts.is_empty()).then_some(ReadOnlyCuts { cuts, cuts_more })
}

/// A count drawn around the caps.
fn around_cap(rng: &mut Rng, zero_ok: bool) -> usize {
    let lo = usize::from(!zero_ok);
    match rng.below(3) {
        0 => lo + rng.below(4) as usize,
        1 => 15 + rng.below(3) as usize,
        _ => lo + rng.below(20) as usize,
    }
}

fn pick(rng: &mut Rng, universe: usize, n: usize, fmt: &dyn Fn(usize) -> String) -> Files {
    let mut all: Vec<usize> = (0..universe).collect();
    for i in (1..all.len()).rev() {
        let j = rng.below(i as u64 + 1) as usize;
        all.swap(i, j);
    }
    all.into_iter().take(n.min(universe)).map(|x| fmt(x).into_bytes()).collect()
}

fn draw(rng: &mut Rng) -> World {
    let n = 1 + rng.below(5) as usize;
    let mut truths = Vec::new();
    let mut kinds = Vec::new();
    // Shared universes so observers overlap; cutter universe small enough
    // that the 16-cutter cap is hit and dropped cutters overlap others.
    let cut_universe = 18 + rng.below(10) as usize;
    let file_universe = 18 + rng.below(8) as usize;
    for _ in 0..n {
        let nc = around_cap(rng, true);
        let cutters = pick(rng, cut_universe, nc, &|x| format!("/v/c{x:02}.h"));
        let mut t = Truth::new();
        for c in cutters {
            let ne = around_cap(rng, true);
            let nt = if ne == 0 { around_cap(rng, false) } else { around_cap(rng, true) / 2 };
            let e = pick(rng, file_universe, ne, &|x| format!("/s/e{x:02}.h"));
            let tn = pick(rng, file_universe, nt, &|x| format!("/s/t{x:02}.h"));
            t.insert(c, (e, tn));
        }
        truths.push(t);
        kinds.push(match rng.below(11) {
            0 | 1 => Kind::Verified,
            2 | 3 => Kind::Mismatch,
            4 | 5 => Kind::Stale,
            6 => Kind::StaleMismatch,
            7 => Kind::Noted,
            8 => Kind::UsedVia,
            9 => Kind::StaleKept,
            _ => Kind::Unverifiable,
        });
    }
    World { truths, kinds, strict: rng.chance(2) }
}

fn base() -> Run {
    let mut run = Run::new(vec![rule(KeyKind::Namespace, "n", "m")], None);
    let files = Ownership { owned: vec![b"/s".to_vec()], readonly: vec![], rebuilt: vec![] };
    run.declared = run.declared.clone().with_files(Some(files));
    run
}

fn shard(base: &Run, w: &World, i: usize) -> Shard {
    let tag = 0x60 + u8::try_from(i).unwrap();
    let mut s = match w.kinds[i] {
        Kind::Verified | Kind::Stale | Kind::Noted | Kind::UsedVia | Kind::StaleKept => {
            base.verified(tag)
        }
        Kind::Mismatch | Kind::StaleMismatch => base.mismatch(tag),
        Kind::Unverifiable => base.unverifiable(tag, "r"),
    };
    if matches!(w.kinds[i], Kind::Stale | Kind::StaleMismatch | Kind::Unverifiable) {
        s.rule_use.as_mut().unwrap().uses = vec![used(0, 0, 1)];
    }
    if w.kinds[i] == Kind::UsedVia {
        s.rule_use.as_mut().unwrap().uses = vec![used(0, 1, 0)];
    }
    if w.kinds[i] == Kind::StaleKept {
        s.rule_use.as_mut().unwrap().uses = vec![common::used_kept(0, 0, 0, 1)];
    }
    if w.kinds[i] == Kind::Noted {
        s.names = Some(Names {
            units: vec![NamesEntry { key: common::key(9), names: common::d(9) }],
            notes: vec![NameNote {
                key: common::key(9),
                file: b"/h9.h".to_vec(),
                name: "n9".to_owned(),
            }],
        });
    }
    s.read_only_cuts = section_of(&w.truths[i]);
    s.validate().expect("a valid shard");
    s
}

fn report(w: &World, order: &[usize]) -> Report {
    let mut b = base();
    b.plan_observers = w.truths.len() as u64;
    let mut r = b.report();
    if w.strict {
        r.strict_names();
    }
    for &i in order {
        let s = common::with_named(&shard(&b, w, i));
        r.add_at(i as u64, &s.observer, main_of(i).as_bytes(), Some(&s), common::MAP_OK);
        r.directory_at(i as u64, b"/b");
    }
    r
}

fn p(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

/// What §9.4 says a list prints, from the folded union `u` and greatest
/// `more`; `None` when the list is left out. Also returns whether it is
/// exact and the `n` of `at least n more` (0 for `maybe more`).
fn spec_list(union: &Files, more: u64, open: bool) -> Option<(String, bool, u64)> {
    let u = union.len() as u64;
    let mut parts: Vec<String> = union.iter().take(4).map(|f| p(f)).collect();
    if more == 0 && !open {
        if u == 0 {
            return None;
        }
        if u > 4 {
            parts.push(format!("+{} more", u - 4));
        }
        return Some((parts.join(", "), true, u.saturating_sub(4)));
    }
    let total = if more > 0 { u.max(16 + more) } else { u };
    let n = total.saturating_sub(4);
    parts.push(if n == 0 { "maybe more".to_owned() } else { format!("at least {n} more") });
    Some((parts.join(", "), false, n))
}

struct Facts {
    /// Per observer, the cutters its shard listed and its `cuts_more`.
    kept: Vec<BTreeSet<Vec<u8>>>,
    cuts_more: Vec<u64>,
    sections: Vec<Option<ReadOnlyCuts>>,
}

fn facts(w: &World) -> Facts {
    let sections: Vec<_> = w.truths.iter().map(section_of).collect();
    let kept = sections
        .iter()
        .map(|s| {
            s.as_ref()
                .map_or_else(BTreeSet::new, |s| s.cuts.iter().map(|c| c.file.clone()).collect())
        })
        .collect();
    let cuts_more = sections.iter().map(|s| s.as_ref().map_or(0, |s| s.cuts_more)).collect();
    Facts { kept, cuts_more, sections }
}

fn entry<'a>(f: &'a Facts, i: usize, c: &[u8]) -> Option<&'a ReadOnlyCut> {
    f.sections[i].as_ref()?.cuts.iter().find(|x| x.file == c)
}

/// The expected text lines, from §9.4's words; and the truth checks.
fn expected_text(w: &World, f: &Facts) -> Vec<String> {
    let n = w.truths.len();
    let aff: Vec<usize> = (0..n).filter(|&i| w.affected(i)).collect();
    let shown: Vec<Vec<u8>> = aff
        .iter()
        .flat_map(|&i| f.kept[i].iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let droppers: Vec<(usize, u64, Vec<u8>)> = aff
        .iter()
        .filter(|&&i| f.cuts_more[i] > 0)
        .map(|&i| (i, f.cuts_more[i], f.kept[i].iter().next_back().unwrap().clone()))
        .collect();
    let mut out = Vec::new();
    for c in shown.iter().take(20) {
        let listers: Vec<usize> = aff.iter().copied().filter(|&i| f.kept[i].contains(c)).collect();
        let holders = aff.iter().filter(|&&i| w.truths[i].contains_key(c)).count();
        let open = droppers.iter().any(|(i, _, last)| !f.kept[*i].contains(c) && c > last);
        // Truth: the observer count.
        if open {
            assert!(
                holders >= listers.len(),
                "observers: at least {} but {holders}",
                listers.len()
            );
        } else {
            assert_eq!(holders, listers.len(), "observers exact");
        }
        let mut details = Vec::new();
        for (which, label) in [(0, "entered"), (1, "WP-180 tainted")] {
            let mut union = Files::new();
            let mut more = 0;
            for &i in &listers {
                let e = entry(f, i, c).unwrap();
                let (list, m) = if which == 0 {
                    (&e.entered, e.entered_more)
                } else {
                    (&e.tainted, e.tainted_more)
                };
                union.extend(list.iter().cloned());
                more = more.max(m);
            }
            let truth: Files = aff
                .iter()
                .filter_map(|&i| w.truths[i].get(c))
                .flat_map(|(e, t)| if which == 0 { e.iter() } else { t.iter() }.cloned())
                .collect();
            match spec_list(&union, more, open) {
                None => assert!(truth.is_empty(), "{label} left out but truth {}", truth.len()),
                Some((s, exact, k)) => {
                    let shown_files: Vec<&Vec<u8>> = union.iter().take(4).collect();
                    for x in &shown_files {
                        assert!(truth.contains(*x), "{label}: shown file not in truth");
                    }
                    if exact {
                        assert_eq!(union, truth, "{label}: exact list is not the truth");
                    } else {
                        assert!(
                            truth.len() as u64 >= shown_files.len() as u64 + k,
                            "{label}: at least {k} more after {} shown, truth {}",
                            shown_files.len(),
                            truth.len()
                        );
                    }
                    details.push(format!("{label}: {s}"));
                }
            }
        }
        let suffix =
            if details.is_empty() { String::new() } else { format!("; {}", details.join("; ")) };
        out.push(format!(
            "{} made owned or rebuilt header(s) read-only in {}{} observer(s) (first {}{suffix})",
            p(c),
            if open { "at least " } else { "" },
            listers.len(),
            main_of(listers[0]),
        ));
    }
    // The last line.
    let s = shown.len().saturating_sub(20) as u64;
    let l = droppers
        .iter()
        .map(|(_, m, last)| m.saturating_sub(shown.iter().filter(|c| *c > last).count() as u64))
        .max()
        .unwrap_or(0);
    let h: u64 = droppers.iter().map(|(_, m, _)| m).sum();
    let held: BTreeSet<&Vec<u8>> = aff.iter().flat_map(|&i| w.truths[i].keys()).collect();
    let truth = s + held.iter().filter(|c| !shown.contains(c)).count() as u64;
    if s + h > 0 {
        let line = if s + l == s + h {
            assert_eq!(truth, s + h, "more line exact");
            format!("{} more", s + h)
        } else if s + l > 0 {
            assert!(truth >= s + l, "more line at least");
            format!("at least {} more", s + l)
        } else {
            assert!(truth <= s + h, "more line up to");
            format!("up to {} more", s + h)
        };
        out.push(format!(": {line} (see the report)"));
    } else {
        assert_eq!(truth, 0, "no more line but unnamed cutters");
    }
    out
}

fn printed(r: &Report) -> Vec<String> {
    let text = r.to_text();
    text.lines()
        .filter_map(|l| l.strip_prefix("note: read-only includer"))
        .map(|l| {
            let l = l.strip_prefix(' ').unwrap_or(l);
            // Cut the advice after the parenthesis that closes `(first ...)`.
            match l.find("); this cut") {
                Some(at) => l[..=at].to_owned(),
                None => l.to_owned(),
            }
        })
        .collect()
}

fn expected_json(w: &World, f: &Facts) -> Option<Value> {
    let n = w.truths.len();
    let mut cutters: BTreeSet<Vec<u8>> = BTreeSet::new();
    for i in 0..n {
        cutters.extend(f.kept[i].iter().cloned());
    }
    if cutters.is_empty() {
        return None;
    }
    let s = |b: &[u8]| Value::Str(p(b));
    let u = |x: u64| Value::Int(i128::from(x));
    let cuts = cutters
        .iter()
        .map(|c| {
            let listers: Vec<usize> = (0..n).filter(|&i| f.kept[i].contains(c)).collect();
            let aff: Vec<usize> = listers.iter().copied().filter(|&i| w.affected(i)).collect();
            let (mut e, mut em, mut t, mut tm) = (Files::new(), 0, Files::new(), 0);
            for &i in &listers {
                let x = entry(f, i, c).unwrap();
                e.extend(x.entered.iter().cloned());
                em = em.max(x.entered_more);
                t.extend(x.tainted.iter().cloned());
                tm = tm.max(x.tainted_more);
            }
            let first = aff.first().or(listers.first()).copied().unwrap();
            Value::Object(vec![
                ("file".into(), s(c)),
                ("entered".into(), Value::Array(e.iter().map(|x| s(x)).collect())),
                ("entered_more".into(), u(em)),
                ("tainted".into(), Value::Array(t.iter().map(|x| s(x)).collect())),
                ("tainted_more".into(), u(tm)),
                ("observers".into(), u(listers.len() as u64)),
                ("affected_observers".into(), u(aff.len() as u64)),
                ("first".into(), s(main_of(first).as_bytes())),
            ])
        })
        .collect();
    let cm = f.cuts_more.iter().copied().max().unwrap_or(0);
    Some(Value::Object(vec![("cuts".into(), Value::Array(cuts)), ("cuts_more".into(), u(cm))]))
}

fn json_cuts(r: &Report) -> Option<Value> {
    let j = json::parse(json::write_compact(&r.to_json()).unwrap().as_bytes()).unwrap();
    j.get("agreement").and_then(|a| a.get("read_only_cuts")).cloned()
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for rest in permutations(n - 1) {
        for at in 0..=rest.len() {
            let mut v = rest.clone();
            v.insert(at, n - 1);
            out.push(v);
        }
    }
    out
}

fn check(w: &World, all_orders: bool, rng: &mut Rng) {
    let n = w.truths.len();
    let f = facts(w);
    let id: Vec<usize> = (0..n).collect();
    let r = report(w, &id);
    let ctx = || format!("kinds {:?} strict {}\n{}", w.kinds, w.strict, r.to_text());
    let want = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| expected_text(w, &f)))
        .unwrap_or_else(|_| panic!("truth check failed\n{}", ctx()));
    assert_eq!(printed(&r), want, "text\n{}", ctx());
    assert_eq!(json_cuts(&r), expected_json(w, &f), "json\n{}", ctx());
    let text = r.to_text();
    let js = json::write_compact(&r.to_json()).unwrap();
    let orders = if all_orders {
        permutations(n)
    } else {
        (0..6)
            .map(|_| {
                let mut v = id.clone();
                for i in (1..n).rev() {
                    v.swap(i, rng.below(i as u64 + 1) as usize);
                }
                v
            })
            .collect()
    };
    for o in orders {
        let q = report(w, &o);
        assert_eq!(q.to_text(), text, "order {o:?}\n{}", ctx());
        assert_eq!(json::write_compact(&q.to_json()).unwrap(), js, "order {o:?}");
    }
}

#[test]
fn read_only_cuts_random_truth_spec_checker() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut affected_worlds = 0;
    let mut open_worlds = 0;
    for k in 0..4500 {
        let w = draw(&mut rng);
        let f = facts(&w);
        if (0..w.truths.len()).any(|i| w.affected(i)) {
            affected_worlds += 1;
        }
        if (0..w.truths.len()).any(|i| w.affected(i) && f.cuts_more[i] > 0) {
            open_worlds += 1;
        }
        let all = w.truths.len() <= 4 && k % 2 == 0;
        check(&w, all, &mut rng);
    }
    eprintln!("affected worlds {affected_worlds}, with an affected dropper {open_worlds}");
    assert!(open_worlds > 500);
}
