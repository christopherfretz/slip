//! WP-208 FR1 unit tests: every-memo-at-every-depth invariance (O7, O8),
//! type abort-memo depth keying (O4), class-level `rule_use` preservation on
//! deep re-walks (O5), `max_depth` restoration across `local::number` and
//! `own_spelling::alias_due` (O2, O3), and per-walk abort-memo isolation.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

use crate::keys::{Role, info};
use crate::walk::{DEPTH_LIMIT, TOO_DEEP, Walk};
use crate::{Cause, Detail, Input, Options, ReadOnly};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum MemoQuery {
    Key(u32),
    View(u32, bool),
    Probe(u32),
    Existing(u32),
    Listed(u32),
    Ty(u32, bool),
    Content(u32),
}

fn on_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(crate::STACK_SIZE)
            .spawn_scoped(s, f)
            .expect("spawn walk-stack thread")
            .join()
            .unwrap_or_else(|p| std::panic::resume_unwind(p));
    });
}

/// A walk as `crate::digest` sets one up, with rule use counted and the
/// lists' parents recorded (`record_parents`), so that the harness sees
/// every side channel (WP-208 fix round 2, ruling 6).
fn fresh_walk<'a>(input: &Input<'a>, rules: &'a RuleTable, existing: &'a [Digest]) -> Walk<'a> {
    let mut w = Walk::new(input, rules);
    w.read_only = ReadOnly::NO_FILE;
    w.existing = existing;
    if !rules.is_empty() {
        // As `walk::run_decided` sets them: only under a table.
        w.rule_use = Some(crate::rule_use::Counting::new(&[]));
        w.owned_state.record_parents = true;
    }
    crate::units::collect(&mut w);
    crate::local::number_all(&mut w);
    w.ensure_ns_table();
    w
}

/// What the walk keeps across queries, joined over walks (`absorb`) and
/// compared (`dump`): every side channel a memo hit skips.
#[derive(Default)]
struct Sides {
    counting: crate::rule_use::Counting,
    maps: BTreeMap<(&'static str, u32), String>,
    sets: std::collections::BTreeSet<(&'static str, String)>,
    matched: bool,
    conflicts: Vec<String>,
}

impl Sides {
    fn absorb(&mut self, w: &Walk<'_>) {
        if let Some(c) = &w.rule_use {
            self.conflicts.extend(self.counting.absorb(c));
        }
        let mut put = |name: &'static str, e: DeclId, v: String| {
            if let Some(old) = self.maps.insert((name, e.index()), v.clone())
                && old != v
            {
                self.conflicts.push(format!("{name} {e:?}: {old} and {v}"));
            }
        };
        for (&m, &n) in &w.owned_state.ns_parents {
            put("ns_parents", m, format!("{n:?}"));
        }
        for (&e, k) in &w.owned_state.keyed {
            put("keyed", e, format!("{k:?}"));
        }
        for (&e, c) in &w.existing_state.probe_causes {
            put("probe_causes", e, format!("{c:?}"));
        }
        for (&e, o) in &w.content_operands {
            put("content_operands", e, format!("{o:?}"));
        }
        for (&e, x) in &w.content_emits {
            put("content_emits", e, format!("{x:?}"));
        }
        for &e in &w.content_templated {
            self.sets.insert(("content_templated", format!("{e:?}")));
        }
        for &i in &w.existing_state.used_existing {
            self.sets.insert(("used_existing", format!("{i}")));
        }
        self.matched |= w.rule_matched.get();
    }

    fn dump(&self) -> String {
        format!(
            "{}\nmaps {:?}\nsets {:?}\nmatched {}",
            self.counting.dump(),
            self.maps,
            self.sets,
            self.matched
        )
    }
}

/// The query's result, and what it wrote that its caller reads at once:
/// whether it aborted, its height when it did not, and for a type whether
/// it moved the counters a type hit replays (`left_out`, `op_refs`, the
/// unit's local uses; their callers read whether they moved, never by how
/// much). A key, a probe and a content digest promise none of the three:
/// every stream that reads one through a reference counts the reference
/// itself (`Walk::write_ref`, `ns_refs.rs`), before asking, and a hit on
/// those memos has never replayed them.
fn run_query(w: &mut Walk<'_>, q: MemoQuery, depth: u32, tys: &[QualType]) -> String {
    let id = DeclId::new;
    w.depth = depth;
    w.max_depth = depth;
    let before = (w.aborts, w.left_out, w.op_refs, w.unit.local_uses);
    let r = match q {
        MemoQuery::Key(e) => format!("{:?}", w.key(id(e))),
        MemoQuery::View(e, b) => format!("{:?}", w.view_key(id(e), b)),
        MemoQuery::Probe(e) => format!("{:?}", w.probe_u(id(e))),
        MemoQuery::Existing(e) => format!("{:?}", w.existing_res(id(e))),
        MemoQuery::Listed(e) => format!("{:?}", w.listed_res(id(e))),
        MemoQuery::Ty(t, b) => format!("{:?}", w.type_digest(tys[t as usize], b)),
        MemoQuery::Content(e) => format!("{:?}", w.content_hash(id(e))),
    };
    assert_eq!(w.depth, depth, "balanced depth after {q:?}@{depth}");
    let aborted = w.aborts != before.0;
    let height = if aborted { None } else { Some(w.max_depth - depth) };
    let r = if matches!(q, MemoQuery::Ty(..)) {
        format!(
            "{r} aborted={aborted} height={height:?} left_out={} op_refs={} local_uses={}",
            w.left_out != before.1,
            w.op_refs != before.2,
            w.unit.local_uses != before.3
        )
    } else {
        format!("{r} aborted={aborted} height={height:?}")
    };
    w.depth = 0;
    w.max_depth = 0;
    r
}

fn shuffle<T: Clone>(v: &[T], seed: u64) -> Vec<T> {
    let mut out = v.to_vec();
    let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for i in (1..out.len()).rev() {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(s >> 33).unwrap() % (i + 1);
        out.swap(i, j);
    }
    out
}

fn wrap(inner: &str, n: usize) -> String {
    let mut s = inner.to_owned();
    for _ in 0..n {
        s = format!("W<{s}>");
    }
    s
}

fn d_chain_src(dchain: usize) -> (String, String) {
    let mut s = String::from("template <class T> struct W {};\n");
    for i in 1..=dchain {
        writeln!(s, "struct D{i} {{").unwrap();
    }
    s.push_str("static const int v = 1; static int sv;\n");
    for _ in 1..=dchain {
        s.push_str("};\n");
    }
    let mut d = String::from("D1");
    for i in 2..=dchain {
        write!(d, "::D{i}").unwrap();
    }
    writeln!(s, "using DT = {d};").unwrap();
    (s, d)
}

fn ns_rule(from: &str, to: &str) -> Rule {
    Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(to.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(from.as_bytes().to_vec()),
    }
}

fn collect_queries(
    p: &slip_kiln::snippet::Parsed<'_>,
    input: &Input<'_>,
    rules: &RuleTable,
) -> (Vec<QualType>, Vec<MemoQuery>) {
    let probe_on = !rules.is_empty();
    let w0 = Walk::new(input, rules);
    let mut tys: Vec<QualType> = Vec::new();
    let mut qs: Vec<MemoQuery> = Vec::new();
    let mut seen = HashSet::new();
    for d in p.ast.decls.ids() {
        if let Some(t) = p.ast.decls.get(d).ty() {
            let i = u32::try_from(tys.len()).unwrap();
            tys.push(t);
            qs.push(MemoQuery::Ty(i, false));
            qs.push(MemoQuery::Ty(i, true));
        }
        let e = w0.entity(d);
        if !seen.insert(e) {
            continue;
        }
        let kind = p.ast.decls.get(e).kind();
        let i = e.index();
        match info(kind).role {
            Role::Content(_) => qs.push(MemoQuery::Content(i)),
            Role::Entity(_) => {
                qs.push(MemoQuery::Key(i));
                if kind == DeclKind::Namespace {
                    qs.push(MemoQuery::View(i, false));
                    qs.push(MemoQuery::View(i, true));
                    if probe_on {
                        qs.push(MemoQuery::Listed(i));
                    }
                } else if probe_on {
                    qs.push(MemoQuery::Probe(i));
                    qs.push(MemoQuery::Existing(i));
                }
            }
            _ => {}
        }
    }
    (tys, qs)
}

/// The depths `check_every_memo` asks at, when no others are given.
const DEPTHS: [u32; 9] = [0, 1, 80, 140, 170, 195, 198, 199, 200];

fn check_every_memo(
    label: &str,
    src: &str,
    rules: &RuleTable,
    existing_names: &[&str],
    depths: &[u32],
) {
    check_every_memo_in(label, (src, "c++20"), rules, existing_names, depths);
}

/// [`check_every_memo`] of `src` under the language standard `std`.
fn check_every_memo_in(
    label: &str,
    (src, std): (&str, &str),
    rules: &RuleTable,
    existing_names: &[&str],
    depths: &[u32],
) {
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{label}: {}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let mut existing: Vec<Digest> = Vec::new();
        if !existing_names.is_empty() {
            let plain = crate::records::records(
                &input,
                &RuleTable::empty(),
                ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap();
            for n in existing_names {
                existing.push(plain.iter().find(|r| r.name.starts_with(n)).expect(n).id);
            }
            existing.sort();
        }
        let (tys, qs) = collect_queries(p, &input, rules);
        let mut cold: BTreeMap<(MemoQuery, u32), String> = BTreeMap::new();
        // The side channels of every cold query, joined: what any order of
        // them in one walk must end with.
        let mut cold_sides = Sides::default();
        for &q in &qs {
            for &d in depths {
                let mut w = fresh_walk(&input, rules, &existing);
                cold.insert((q, d), run_query(&mut w, q, d, &tys));
                cold_sides.absorb(&w);
            }
        }
        let mut problems = Vec::new();
        problems.extend(cold_sides.conflicts.iter().map(|c| format!("cold: {c}")));
        let cold_dump = cold_sides.dump();
        let check_sides = |name: &str, w: &Walk<'_>, problems: &mut Vec<String>| {
            let mut warm = Sides::default();
            warm.absorb(w);
            problems.extend(warm.conflicts.iter().map(|c| format!("{name}: {c}")));
            let warm_dump = warm.dump();
            if warm_dump != cold_dump {
                let (a, b): (Vec<_>, Vec<_>) =
                    (warm_dump.split(';').collect(), cold_dump.split(';').collect());
                let only_warm: Vec<_> = a.iter().filter(|x| !b.contains(x)).take(5).collect();
                let only_cold: Vec<_> = b.iter().filter(|x| !a.contains(x)).take(5).collect();
                problems.push(format!(
                    "{name}: side channels differ; warm only {only_warm:?}; cold only {only_cold:?}"
                ));
            }
        };
        // W1: warm every query at depth 0, then replay at every depth.
        {
            let mut w = fresh_walk(&input, rules, &existing);
            for &q in &qs {
                let _ = run_query(&mut w, q, 0, &tys);
            }
            for &d in depths {
                for &q in &qs {
                    let r = run_query(&mut w, q, d, &tys);
                    if r != cold[&(q, d)] {
                        problems.push(format!("W1 {q:?}@{d}: warm {r} cold {}", cold[&(q, d)]));
                    }
                }
            }
            check_sides("W1", &w, &mut problems);
        }
        let pairs: Vec<(MemoQuery, u32)> = cold.keys().copied().collect();
        let mut deep_first = pairs.clone();
        deep_first.sort_by_key(|&(q, d)| (std::cmp::Reverse(d), q));
        let mut rev = pairs.clone();
        rev.reverse();
        let orders = [("shuf1", shuffle(&pairs, 1)), ("deep-first", deep_first), ("rev", rev)];
        for (ord_name, order) in orders {
            let mut w = fresh_walk(&input, rules, &existing);
            for &(q, d) in &order {
                let r = run_query(&mut w, q, d, &tys);
                if r != cold[&(q, d)] {
                    problems.push(format!("{ord_name} {q:?}@{d}: warm {r} cold {}", cold[&(q, d)]));
                }
            }
            check_sides(ord_name, &w, &mut problems);
        }
        assert!(
            problems.is_empty(),
            "{label}: {} problems (first 10):\n{}",
            problems.len(),
            problems.iter().take(10).cloned().collect::<Vec<_>>().join("\n")
        );
    })
    .expect("parses");
}

/// WP-208 SF2: cut-down every-memo-at-every-depth probe without rules,
/// covering `Key`, `View`, `Ty`, and `Content` (`static_assert`, `friend`,
/// `using namespace`), killing O7 (`content` height 0) individually.
#[test]
fn every_memo_at_every_depth_no_rules() {
    on_stack(|| {
        let (mut s, d) = d_chain_src(35);
        for k in [10usize, 25, 50] {
            let w = wrap("DT", k);
            writeln!(s, "void f{k}({w}); {w}* pv{k};").unwrap();
            writeln!(s, "static_assert(sizeof({w}) > 0);").unwrap();
            writeln!(s, "template <class T = {w}> struct X{k} {{}}; X{k}<>* xx{k};").unwrap();
        }
        writeln!(s, "template <class T> auto dt(T t) -> decltype(t + {d}::v);").unwrap();
        s.push_str("template <auto P> struct N {};\n");
        writeln!(s, "N<&{d}::sv> nsv; N<&nsv> nn1;").unwrap();
        for i in 1..=30 {
            writeln!(s, "namespace n{i} {{ int m{i}();").unwrap();
        }
        for _ in 1..=30 {
            s.push_str("}\n");
        }
        let mut ns_path = String::from("n1");
        for i in 2..=30 {
            write!(ns_path, "::n{i}").unwrap();
        }
        writeln!(s, "using namespace {ns_path};").unwrap();
        check_every_memo("norules", &s, &RuleTable::empty(), &[], &DEPTHS);
    });
}

/// WP-208 SF2: cut-down every-memo-at-every-depth probe with rules and
/// `existing`, covering `Key`, `View`, `Probe`, `Existing`, `Listed`, `Ty`,
/// and `Content`, killing O8 (`probe_u` height 0) and O7 individually.
#[test]
fn every_memo_at_every_depth_rules_existing() {
    on_stack(|| {
        let (mut s, _d) = d_chain_src(35);
        s.push_str("namespace acme { int keep(); }\nnamespace other { int y(); }\n");
        for k in [10usize, 25, 50] {
            let w = wrap("DT", k);
            writeln!(s, "namespace acme {{ void p{k}({w}); {w}* v{k}; }}").unwrap();
            writeln!(s, "namespace acme {{ static_assert(sizeof({w}) > 0); }}").unwrap();
            writeln!(
                s,
                "namespace acme {{ template <class T> struct TF{k} {{ friend void tf{k}(TF{k}, {w}) {{}} }}; inline void use{k}() {{ tf{k}(TF{k}<int>{{}}, {w}{{}}); }} }}"
            )
            .unwrap();
        }
        s.push_str("namespace acme {\n");
        for i in 1..=20 {
            writeln!(s, "namespace q{i} {{ int m{i}();").unwrap();
        }
        for _ in 1..=20 {
            s.push_str("}\n");
        }
        s.push_str("}\n");
        let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
        check_every_memo(
            "rules",
            &s,
            &rules,
            &["acme::keep()", "acme::p10(", "acme::q1::q2::q3::m3("],
            &DEPTHS,
        );
    });
}

/// The depths at which the key cycle below is cut off past the limit
/// (fix round 3's re-check found its wrong answers at 172 to 187), and 0.
fn cycle_depths() -> Vec<u32> {
    std::iter::once(0).chain(168..=192).collect()
}

/// WP-208 fix round 3, MF-C1 (the re-check's WA-C1): a key cycle through a
/// closure in a signature (`f`'s key needs its type, which needs the
/// closure's key, whose parent is `f`'s key), asked for at every depth
/// where its cut-off is near the limit, in four orders against a cold
/// walk. A pure abort stored where `f`'s key was not in progress was
/// served where it was, and gave `walk/depth` (or other bytes) where the
/// cold walk gives `key/cycle`.
#[test]
fn key_cycle_every_depth() {
    on_stack(|| {
        let s = format!(
            "template <class T> struct W {{}};\ntemplate <auto F> struct A {{}};\n\
             void f({}* p);\nA<&f>* r1;\nW<decltype(&f)>* r2;\n",
            wrap("decltype([] {})", 3)
        );
        check_every_memo("cycle", &s, &RuleTable::empty(), &[], &cycle_depths());
    });
}

/// [`key_cycle_every_depth`] under a rule, with `f` in the owned
/// namespace and an existing name: the probe keys, the existing and
/// listed answers and the views as well.
#[test]
fn key_cycle_every_depth_rules() {
    on_stack(|| {
        let s = format!(
            "template <class T> struct W {{}};\ntemplate <auto F> struct A {{}};\n\
             namespace acme {{ void f({}* p); void g(); }}\n\
             A<&acme::f>* r1;\nW<decltype(&acme::f)>* r2;\n",
            wrap("decltype([] {})", 3)
        );
        let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
        check_every_memo("cycle-rules", &s, &rules, &["acme::g("], &cycle_depths());
    });
}

/// WP-208 fix round 3, a variant of MF-C1 beyond the in-progress sets: a
/// consteval block's content digest (the key of the block, the parent of
/// the closures in it) asked for under a type digest wrote its lambda as
/// `local/lambda-in-type`, the type digest's context, and the content and
/// key memos served that where the block is asked for alone, and the
/// other way round. On main at depth 0 (clean memos) as well; near the
/// limit, a pure abort of the block or of the keys under it.
#[test]
fn content_digest_ignores_the_type_around() {
    on_stack(|| {
        let src = "consteval { decltype([] {})* p = nullptr; (void)p; }\n";
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++26",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let rules = RuleTable::empty();
                let (tys, qs) = collect_queries(p, &input, &rules);
                let asked: Vec<MemoQuery> = qs
                    .into_iter()
                    .filter(|q| matches!(q, MemoQuery::Key(_) | MemoQuery::Content(_)))
                    .collect();
                assert!(
                    asked.iter().any(|q| matches!(q, MemoQuery::Content(_))),
                    "a content query"
                );
                let mut warm = fresh_walk(&input, &rules, &[]);
                for t in 0..tys.len() {
                    let t = u32::try_from(t).unwrap();
                    let _ = run_query(&mut warm, MemoQuery::Ty(t, false), 0, &tys);
                }
                let mut bad = Vec::new();
                for &q in &asked {
                    let cold = run_query(&mut fresh_walk(&input, &rules, &[]), q, 0, &tys);
                    let after = run_query(&mut warm, q, 0, &tys);
                    if after != cold {
                        bad.push(format!("{q:?}: after the types {after} alone {cold}"));
                    }
                }
                assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
            },
        )
        .expect("parses");
    });
}

/// [`content_digest_ignores_the_type_around`] near the limit (C++26, the
/// re-check's harness): a closure chain in a signature and in a consteval
/// block, every memo at depth 0 and where its cut-off is near the limit,
/// in four orders against a cold walk.
#[test]
fn content_digest_in_a_type_every_depth() {
    on_stack(|| {
        let s = format!(
            "template <class T> struct W {{}};\ntemplate <auto F> struct A {{}};\n\
             void f({0}* p);\n\
             consteval {{ {0}* q = nullptr; A<&f>* r = nullptr; (void)q; (void)r; }}\n\
             A<&f>* r1;\n",
            wrap("decltype([] {})", 1)
        );
        let depths: Vec<u32> = std::iter::once(0).chain(186..=199).collect();
        check_every_memo_in("consteval", (&s, "c++26"), &RuleTable::empty(), &[], &depths);
    });
}

/// WP-208 SF2 (kills O4): within one type walk, the same type `T` is reached
/// first deep (past `DEPTH_LIMIT`, populating `abort_memo`) and then shallow
/// (fitting cleanly). Without depth-keyed `abort_memo`, the shallow second
/// occurrence wrongly hits the deep aborted entry.
#[test]
fn type_abort_memo_deep_then_shallow() {
    on_stack(|| {
        let mut src = String::from(
            "template <class T> struct W {};\n\
             template <class A, class B> struct Pair {};\n",
        );
        // `T` has intrinsic height 3*10 + 1 = 31.
        let t = wrap("int", 10);
        // Left arm wraps `T` in W^62 (depth 1 + 2 + 62*3 = 189 -> 189 + 31 = 220 > 200);
        // right arm places `T` shallow (depth 4 -> 4 + 31 = 35 <= 200).
        let deep_t = wrap(&t, 62);
        writeln!(src, "using T = {t};").unwrap();
        writeln!(src, "T t_var;").unwrap();
        writeln!(src, "Pair<{deep_t}, T> deep_then_shallow;").unwrap();

        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let find_var_ty = |name: &str| {
                let d = p
                    .ast
                    .decls
                    .ids()
                    .find(|&id| {
                        let n = p.ast.decls.get(id);
                        n.kind() == DeclKind::Var
                            && matches!(
                                p.ast.names.view(n.name()),
                                DeclNameView::Identifier(s) if p.ast.symbols().as_str(s) == name
                            )
                    })
                    .expect(name);
                p.ast.decls.get(d).ty().expect("var type")
            };
            let t_ty = find_var_ty("t_var");
            let pair_ty = find_var_ty("deep_then_shallow");

            // Cold walk: `T` is NOT in `type_memo` before walking `Pair<W^62<T>, T>`.
            let mut w_cold = Walk::new(&input, &rules);
            let cold_pair = w_cold.type_digest(pair_ty, false);
            assert_eq!(cold_pair.cause, Some(TOO_DEEP));
            // `T` was walked cleanly on the shallow right arm, so `T` must be clean at depth 0.
            let t_after = w_cold.type_digest(t_ty, false);
            assert_eq!(t_after.cause, None, "shallow T after deep abort must be clean");

            // Warm walk: warm `T` at depth 0 first, then walk `Pair<W^62<T>, T>`.
            let mut w_warm = Walk::new(&input, &rules);
            let t_warm = w_warm.type_digest(t_ty, false);
            assert_eq!(t_warm.cause, None);
            let warm_pair = w_warm.type_digest(pair_ty, false);
            assert_eq!(
                cold_pair, warm_pair,
                "Pair<W^62<T>, T> digest must not let deep abort poison shallow right-hand T"
            );

            // Direct deep-then-shallow on one Walk: depth 190 aborts, depth 0 must succeed cleanly.
            let mut w_direct = Walk::new(&input, &rules);
            w_direct.depth = 190;
            w_direct.max_depth = 190;
            let deep_res = w_direct.type_digest(t_ty, false);
            assert_eq!(deep_res.cause, Some(TOO_DEEP));
            w_direct.depth = 0;
            w_direct.max_depth = 0;
            let shallow_res = w_direct.type_digest(t_ty, false);
            assert_eq!(shallow_res.cause, None, "depth-0 T must not hit depth-190 abort_memo");
            assert_eq!(shallow_res, t_warm);
        })
        .expect("parses");
    });
}

/// WP-208 SF2 (kills O5): a class-level rule on `Outer::Target` (height 2),
/// keyed shallow first and then re-walked deep at pointer depths 194..=200
/// (hitting `depth == 199` where `Target` enters and parent `Outer` aborts),
/// must preserve `rule_use` (`via == 1`) without forgetting `Target`.
#[test]
fn deep_rewalk_keeps_class_rule_use() {
    on_stack(|| {
        let base = "struct Outer { struct Target {}; };\nvoid shallow_use(Outer::Target);\n";
        let parse_and_digest = |src: &str, rules: &RuleTable| {
            let files = [("main.cpp", src)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse_with_tables(
                &snippet,
                &slip_kiln::snippet::Extra::default(),
                |p| {
                    assert_eq!(p.errors, 0, "{}", p.diagnostics);
                    let path =
                        |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    let opts = Options {
                        rules,
                        read_only: ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: true,
                        owned_lists: false,
                        symbols: false,
                        reach_net: false,
                        tokens: &[],
                    };
                    crate::digest(&input, &opts)
                },
            )
            .expect("parses")
        };

        // Resolve `Outer`'s KeyId under no rule to build the class-level rule on `Outer::Target`.
        let outer_id = {
            let files = [("main.cpp", base)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse(&snippet, |p| {
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let recs = crate::records::records(
                    &input,
                    &RuleTable::empty(),
                    ReadOnly::EVERY_FILE,
                    &[],
                    &[],
                    &[],
                )
                .unwrap();
                recs.iter().find(|r| r.name == "Outer").expect("Outer").id
            })
            .expect("parses")
        };

        let rules = RuleTable::new(vec![Rule {
            kind: KeyKind::Class,
            parent: Parent::Unit(outer_id),
            name: Name::Identifier(b"Target".to_vec()),
            disc: None,
            to_parent: Parent::Unit(outer_id),
            to_name: Name::Identifier(b"OldTarget".to_vec()),
        }])
        .unwrap();

        let control = parse_and_digest(base, &rules);
        assert_eq!(control.rule_use.len(), 1);
        assert_eq!(control.rule_use[0].via, 1, "control must count Outer::Target once");

        for stars in 194..=200 {
            let mut src = base.to_owned();
            writeln!(src, "void deep_use(Outer::Target {});", "*".repeat(stars)).unwrap();
            let got = parse_and_digest(&src, &rules);
            assert_eq!(
                got.rule_use, control.rule_use,
                "deep re-walk at {stars} pointers must not drop class-level rule_use"
            );
            if stars >= 198 {
                assert!(
                    got.causes.iter().any(|(_, c)| *c == TOO_DEEP),
                    "expected walk/depth at {stars} pointers"
                );
            }
        }
    });
}

/// WP-208 SF2 (kills O2 and O3): triggers `local::number` and
/// `own_spelling::alias_due` while `w.depth > inner_max_depth` so the
/// `debug_assert!(self.max_depth >= self.depth)` in `enter`/`finish_height`
/// catches any failure to restore `w.max_depth`.
#[test]
fn max_depth_restored_across_local_and_alias_due() {
    on_stack(|| {
        let src = "\
template <class T> struct W {};
typedef int PlainAlias;
void host() {
    struct Local {};
    W<W<W<W<W<Local>>>>> deep_local;
    (void)deep_local;
}
struct WrapAlias {
    W<W<W<W<W<PlainAlias>>>>> field;
};
";
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    owned_lists: false,
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let out = crate::digest(&input, &opts);
                assert!(out.causes.is_empty(), "unexpected causes: {:?}", out.causes);

                // Also directly call `key(Local)` from `depth = 10` on a fresh Walk
                // (without pre-running `number_all`) so `local::number` runs inside
                // `key` while `depth == 10 > inner_max_depth`.
                let local_cls = p
                    .ast
                    .decls
                    .ids()
                    .find(|&id| {
                        let n = p.ast.decls.get(id);
                        n.kind() == DeclKind::CXXRecord
                            && matches!(
                                p.ast.names.view(n.name()),
                                DeclNameView::Identifier(s) if p.ast.symbols().as_str(s) == "Local"
                            )
                    })
                    .expect("Local");
                let mut w = Walk::new(&input, &rules);
                w.depth = 10;
                w.max_depth = 10;
                let k = w.key(local_cls);
                assert!(matches!(k, crate::keys::KeyRes::Key { cause: None, .. }));
                assert!(w.max_depth >= w.depth);
                w.depth = 0;
                w.max_depth = 0;

                // Directly trigger `own_spelling::left_out_of_type` -> `alias_due`
                // from `depth = 10` on `W^5<PlainAlias>` so `alias_due` runs at
                // `depth = 10` on a depth-1 typedef `PlainAlias`.
                let field = p
                    .ast
                    .decls
                    .ids()
                    .find(|&id| {
                        let n = p.ast.decls.get(id);
                        n.kind() == DeclKind::Field
                            && matches!(
                                p.ast.names.view(n.name()),
                                DeclNameView::Identifier(s) if p.ast.symbols().as_str(s) == "field"
                            )
                    })
                    .expect("field");
                let field_ty = p.ast.decls.get(field).ty().expect("field ty");
                let mut w2 = Walk::new(&input, &rules);
                w2.depth = 10;
                w2.max_depth = 10;
                let mut s = crate::stream::Stream::new();
                crate::own_spelling::left_out_of_type(&mut w2, &mut s, field_ty, None);
                // Calling `enter()` right after `alias_due` asserts `max_depth >= depth`.
                assert!(w2.enter());
                w2.leave();
                w2.depth = 0;
                w2.max_depth = 0;
            },
        )
        .expect("parses");
    });
}

/// WP-208 MF1: verifies per-walk abort memos (`key_abort_memo`, `abort_memo`,
/// `content_abort_memo`, `const_abort_memo_by_value`, `probe_u_abort`) are
/// populated on depth-aborted walks and properly swapped with `ProbeMemos`.
#[test]
fn abort_memos_populate_and_isolate_probes() {
    on_stack(|| {
        // Linear 68-level chain (`W^68<int>`, height 205 > 200): even if an
        // abort memo is disabled by a mutant, the test terminates quickly and
        // kills the mutant deterministically via the 0-extra-bytes assertion.
        let mut src = String::from("template <class T> struct W {};\n");
        let w68 = wrap("int", 68);
        writeln!(src, "using T68 = {w68};").unwrap();
        src.push_str("void use_t(T68);\nstatic_assert(sizeof(T68) > 0);\n");
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let mut w = Walk::new(&input, &rules);
                crate::units::collect(&mut w);
                crate::local::number_all(&mut w);
                for &(e, _) in &w.queue.clone() {
                    let _ = w.key(e);
                }
                assert!(!w.key_abort_memo.is_empty(), "key_abort_memo must be populated");
                assert!(
                    !w.abort_memo.is_empty(),
                    "type abort_memo must persist across key boundaries"
                );
                assert!(
                    !w.content_abort_memo.is_empty(),
                    "content_abort_memo must be populated for deep static_assert"
                );
                // Re-querying an aborted key and an aborted type at the same depth
                // must hit `key_abort_memo` / `abort_memo` without hashing any extra bytes.
                let use_t = p
                    .ast
                    .decls
                    .ids()
                    .find(|&id| {
                        let n = p.ast.decls.get(id);
                        n.kind() == DeclKind::Function
                            && matches!(
                                p.ast.names.view(n.name()),
                                DeclNameView::Identifier(s) if p.ast.symbols().as_str(s) == "use_t"
                            )
                    })
                    .expect("use_t");
                let use_t_ty = p.ast.decls.get(use_t).ty().expect("use_t ty");
                let _ = w.type_digest(use_t_ty, false);
                let bytes_before_hits = w.bytes;
                let k_hit = w.key(use_t);
                let t_hit = w.type_digest(use_t_ty, false);
                assert!(matches!(k_hit, crate::keys::KeyRes::Key { cause: Some(TOO_DEEP), .. }));
                assert_eq!(t_hit.cause, Some(TOO_DEEP));
                assert_eq!(
                    w.bytes, bytes_before_hits,
                    "abort_memo and key_abort_memo hits must hash 0 additional bytes"
                );
                // Probe swap isolates abort memos from normal memos.
                let saved = w.enter_probe();
                assert!(w.key_abort_memo.is_empty(), "probe mode starts with fresh key_abort_memo");
                assert!(w.abort_memo.is_empty(), "probe mode starts with fresh type abort_memo");
                assert!(
                    w.content_abort_memo.is_empty(),
                    "probe mode starts with fresh content_abort_memo"
                );
                w.leave_probe(saved);
                assert!(!w.key_abort_memo.is_empty(), "normal key_abort_memo restored after probe");

                // Check `DEPTH_LIMIT` bound on every stored depth key.
                assert!(w.key_abort_memo.keys().all(|&(_, _, d)| d <= DEPTH_LIMIT));
                assert!(w.abort_memo.keys().all(|&(_, _, d)| d <= DEPTH_LIMIT));
                assert!(w.content_abort_memo.keys().all(|&(_, d)| d <= DEPTH_LIMIT));
                assert_eq!(
                    first_too_deep_cause(&input, &rules),
                    Some(Cause::Unaccounted("walk/depth"))
                );
            },
        )
        .expect("parses");
    });
}

fn first_too_deep_cause(input: &Input<'_>, rules: &RuleTable) -> Option<Cause> {
    let opts = Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::All,
        names: false,
        rule_use: false,
        owned_lists: false,
        symbols: false,
        reach_net: false,
        tokens: &[],
    };
    let out = crate::digest(input, &opts);
    out.causes.iter().find(|(_, c)| *c == TOO_DEEP).map(|(_, c)| *c)
}

/// WP-208 fix round 2, SF-C: what a content-keyed entity's unit reads of
/// it (its operand unit, emits and templated mark, `units::write`) does
/// not depend on which deep computation came last. The entity (a
/// `static_assert` naming a function whose key is past the depth limit)
/// is never clean; its
/// unit asks for it at depth 0 and hits the abort memo the first depth-0
/// computation stored. Two deep entry depths, in both orders, against a
/// walk that only ever computed it at depth 0.
#[test]
fn content_side_channels_do_not_depend_on_the_deep_depth() {
    on_stack(|| {
        let (mut src, _) = d_chain_src(205);
        src.push_str("template <class T> constexpr bool ok = true;\nint g(DT*);\n");
        src.push_str("static_assert(ok<decltype(&g)>);\n");
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let sa = p
                .ast
                .decls
                .ids()
                .find(|&d| matches!(info(p.ast.decls.get(d).kind()).role, Role::Content(_)))
                .expect("the static_assert");
            let seen = |depths: &[u32]| {
                let mut w = fresh_walk(&input, &rules, &[]);
                let mut res = Vec::new();
                for &d in depths {
                    w.depth = d;
                    w.max_depth = d;
                    res.push(w.content_hash(sa));
                    w.depth = 0;
                    w.max_depth = 0;
                }
                let at_0 = *res.last().expect("a depth-0 query last");
                assert_eq!(at_0.cause, Some(TOO_DEEP), "never clean");
                (
                    at_0,
                    w.content_operands.get(&sa).cloned(),
                    w.content_emits.get(&sa).cloned(),
                    w.content_templated.contains(&sa),
                )
            };
            let cold = seen(&[0]);
            assert!(cold.1.is_some(), "the depth-0 computation keeps its operands");
            // Past 196 its operand unit differs by the entry depth.
            for order in [[0, 197, 198, 0], [0, 198, 197, 0], [197, 0, 199, 0], [199, 198, 0, 0]] {
                assert_eq!(seen(&order), cold, "{order:?}");
            }
        })
        .expect("parses");
    });
}

/// WP-208 fix round 2, SF-A (kills X4: the type abort memo stores a result
/// that met `NODE_LIMIT`): a type whose stream holds an expression
/// (`decltype(t + 1)`), asked with the statement and expression levels
/// already at `NODE_LIMIT`, stops there; that depends on the levels around
/// it, not on the depth, so no abort memo may keep it. Asked again at the
/// same depth with no level entered, it is what a fresh walk gives.
#[test]
fn a_type_that_met_the_node_limit_is_not_kept() {
    on_stack(|| {
        let src = "template <class T> auto dt(T t) -> decltype(t + 1);\n";
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let ty = p
                .ast
                .decls
                .ids()
                .filter(|&d| p.ast.decls.get(d).kind() == DeclKind::Function)
                .find_map(|d| p.ast.decls.get(d).ty())
                .expect("the function's type");
            let cold = Walk::new(&input, &rules).type_digest(ty, false);
            assert_eq!(cold.cause, None, "clean with no level entered");
            for depth in [0u32, 5] {
                let mut w = Walk::new(&input, &rules);
                w.depth = depth;
                w.max_depth = depth;
                w.node_depth = crate::walk::NODE_LIMIT;
                let (aborts, node_aborts) = (w.aborts, w.node_aborts);
                let stopped = w.type_digest(ty, false);
                assert!(w.node_aborts > node_aborts && w.aborts > aborts, "met NODE_LIMIT");
                assert_ne!(stopped, cold);
                w.node_depth = 0;
                assert_eq!(w.type_digest(ty, false), cold, "at depth {depth}");
            }
        })
        .expect("parses");
    });
}

/// WP-208 fix round 3, SF-C1 (kills K4: the operand unit kept from a
/// computation entered at depth 1 too): the `static_assert` of
/// [`content_side_channels_do_not_depend_on_the_deep_depth`] also names
/// `h`, whose key is `m` levels deep, so that its operand unit differs
/// between entry depths 0 and 1. A computation entered at depth 1 between
/// the depth-0 computation and the depth-0 hit leaves what the unit reads
/// as a walk that computed it at depth 0 only has it.
#[test]
fn content_operands_are_kept_from_depth_0_only() {
    on_stack(|| {
        for m in [196usize, 197] {
            let (mut src, _) = d_chain_src(205);
            for i in 1..=m {
                writeln!(src, "struct E{i} {{").unwrap();
            }
            for _ in 1..=m {
                src.push_str("};\n");
            }
            let path: Vec<String> = (1..=m).map(|i| format!("E{i}")).collect();
            writeln!(src, "using ET = {};", path.join("::")).unwrap();
            src.push_str(
                "template <class T> constexpr bool ok = true;\nint g(DT*);\nint h(ET*);\n",
            );
            src.push_str("static_assert(ok<decltype(&g)> && ok<decltype(&h)>);\n");
            let files = [("main.cpp", src.as_str())];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            let rules = RuleTable::empty();
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let sa = p
                    .ast
                    .decls
                    .ids()
                    .find(|&d| matches!(info(p.ast.decls.get(d).kind()).role, Role::Content(_)))
                    .expect("the static_assert");
                let seen = |depths: &[u32]| {
                    let mut w = fresh_walk(&input, &rules, &[]);
                    let mut last = None;
                    for &d in depths {
                        w.depth = d;
                        w.max_depth = d;
                        last = Some(w.content_hash(sa));
                        w.depth = 0;
                        w.max_depth = 0;
                    }
                    (last, w.content_operands.get(&sa).cloned())
                };
                let cold = seen(&[0]);
                assert!(cold.1.is_some(), "m={m}: the depth-0 computation keeps its operands");
                for order in [&[0, 1, 0][..], &[1, 0, 1, 0]] {
                    assert_eq!(seen(order), cold, "m={m} {order:?}");
                }
            })
            .expect("parses");
        }
    });
}
