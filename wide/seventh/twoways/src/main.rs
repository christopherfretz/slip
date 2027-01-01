//! twoways PLAN MAIN GROUP OPTION...: the digest of one group of a unit's unchanged source, read with the recording options given.
//!
//! MAIN and GROUP are ends of paths. OPTION: pp, extents, literals, odr, written, overlay (each input below SLIP_ROOT is given
//! through the overlay with its own bytes), relaxed (the walk of a judging job). The map's own options (lookups, written_refs)
//! are always on. With TWOWAYS_UNITS=FILE the units of the group are written there: key, digest, flags, name.
use slip_digest::{Detail, Options, ReadOnly, Relax, RelaxSide, RelaxTables, digest, digest_relaxed, map::with_input};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Phase, Plan, keys::RuleTable};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (main, group, on) = (a[1].as_bytes(), a[2].as_bytes(), &a[3..]);
    let has = |w: &str| on.iter().any(|o| o == w);
    let plan = Plan::from_bytes(&std::fs::read(&a[0]).unwrap()).unwrap();
    let o = plan.observers.iter().find(|o| o.main.path.ends_with(main)).unwrap();
    let mut p = ParseOptions::default();
    (p.lookups, p.written_refs) = (true, true);
    p.pp_record = has("pp");
    p.decl_extents_only = has("extents");
    p.builtin_literals = has("literals");
    p.odr_uses = has("odr");
    p.written = has("written");
    let root = std::env::var("SLIP_ROOT").unwrap_or_default();
    let mut given: Vec<(Vec<u8>, Arc<[u8]>)> = Vec::new();
    if has("overlay") {
        let (s, _) = parse_observer_with(o, Phase::Map, 0, p, |_| ()).unwrap();
        for f in s.inputs.unwrap() {
            if f.path.starts_with(root.as_bytes()) {
                let b = std::fs::read(std::str::from_utf8(&f.path).unwrap()).unwrap();
                given.push((f.path.clone(), b.into()));
            }
        }
        given.sort();
    }
    let entries: Vec<_> = given.iter().map(|(p, b)| (p.as_slice(), Arc::clone(b))).collect();
    p.overlay = &entries;
    let rules = RuleTable::empty();
    let opts = Options {
        rules: &rules, read_only: ReadOnly::EVERY_FILE, existing: &[], existing_local: &[], existing_openings: &[],
        detail: Detail::All, names: true, rule_use: false, reach_net: false, tokens: &[], owned_lists: false, symbols: None,
    };
    let (_, out) = parse_observer_with(o, Phase::Map, 0, p, |unit| {
        if std::env::var_os("TWOWAYS_TYPES").is_some() {
            use slip_kiln::kiln::ast::{QualType, TypeId, types::{PrintOptions, TypeView, print_type}};
            let ast = unit.ast();
            let t = &ast.types;
            for i in 1..=t.len() as u32 {
                let Some(id) = TypeId::try_new(i) else { continue };
                let TypeView::ConstantArray(a) = t.view(id) else { continue };
                if a.size != 3 { continue }
                let c = t.canonical(QualType::unqual(id));
                println!("type {i} canonical={} of {:?} size_expr={} elem={:?} elem_canonical={:?} elem_view={:?} flags={:?}: {}", t.is_canonical(id), c,
                    a.size_expr.is_some(), a.elem, t.canonical(a.elem), t.view(a.elem.ty()), t.flags(id), print_type(t, ast, QualType::unqual(id), PrintOptions::CANONICAL));
            }
        }
        with_input(unit, &|p: &[u8]| p.to_vec(), |input| {
            if has("relaxed") {
                digest_relaxed(input, &opts, &[], Relax::for_strings(RelaxTables::from_unit(unit), RelaxSide::Pre, &[]))
            } else {
                digest(input, &opts)
            }
        }).unwrap()
    }).unwrap();
    let out = out.unwrap();
    if let (Ok(keys), Ok(to)) = (std::env::var("TWOWAYS_TRACE"), std::env::var("TWOWAYS_UNITS")) {
        // The stream of each unit whose key starts with one of the words, with its marks: kind, place, offset.
        let mut want: Vec<_> = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).map(|u| u.key)
            .filter(|k| keys.split(',').any(|w| k.to_string().starts_with(w))).collect();
        want.sort();
        want.dedup();
        let (_, traced) = parse_observer_with(o, Phase::Map, 0, p, |unit| {
            with_input(unit, &|p: &[u8]| p.to_vec(), |input| slip_digest::trace::trace(input, &opts, &want)).unwrap()
        }).unwrap();
        let mut text = String::new();
        for t in traced.unwrap().traces {
            text += &format!("unit {} {} {} bytes\n", t.key, t.digest, t.stream.len());
            let mut at: Vec<u64> = t.marks.iter().map(|m| m.offset).chain([0, t.stream.len() as u64]).collect();
            at.sort();
            at.dedup();
            for w in at.windows(2) {
                let here: Vec<_> = t.marks.iter().filter(|m| m.offset == w[0]).map(|m| format!("{}@{}:{}", m.node, m.line, m.column)).collect();
                let hex: String = t.stream[w[0] as usize..w[1] as usize].iter().map(|b| format!("{b:02x}")).collect();
                text += &format!("  {} {hex}\n", here.join(" "));
            }
        }
        std::fs::write(format!("{to}.trace"), text).unwrap();
    }
    for g in out.digests.groups.iter().filter(|g| g.file.ends_with(group)) {
        println!("{:?} {} units, {}  [{}]", g.class, g.count, g.digest, on.join(" "));
        if let Ok(to) = std::env::var("TWOWAYS_UNITS") {
            let names: std::collections::BTreeMap<_, _> = out.names.iter().cloned().collect();
            let rows: String = g.units.as_ref().unwrap().iter()
                .map(|u| format!("{:?}\t{}\t{}\t{}\t{}\n", g.class, u.key, u.digest, u.flags, names.get(&u.key).map_or("?", |n| n))).collect();
            std::fs::write(format!("{to}.{:?}", g.class), rows).unwrap();
        }
    }
}
