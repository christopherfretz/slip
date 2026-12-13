use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_digest::query::Keys;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::{
    REF_BUILTIN, REF_DEPENDENT, REF_GROUP, REF_INEXACT, RefLookup, RefQualifier, RefRole,
    RouteKind, SPEC_BUILTIN, WrittenRefId,
};
use slip_kiln::kiln::ast::{decl::DeclKind, ids::DeclId};
use slip_kiln::kiln::source::ExpansionKind;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::transform::Transform;
use slip_model::{Digest, Phase, Plan, hash::content_digest};

#[derive(Clone, Debug)]
struct Site<'a> {
    index: usize,
    a: Digest,
    b: Digest,
    path: &'a str,
    offset: u32,
    digest: &'a str,
}

fn unit_key(keys: &mut Keys<'_>, decl: DeclId) -> Option<Digest> {
    let unit = keys.unit_of(decl).unwrap_or(decl);
    keys.unit_id(unit).ok()
}

fn matches_pick(
    ast: &Ast,
    keys: &mut Keys<'_>,
    found: DeclId,
    candidate: DeclId,
    key: Digest,
) -> bool {
    let mut decl = ast.strip_shadow(found);
    let real_candidate = ast.first(ast.strip_shadow(candidate));
    for _ in 0..8 {
        if ast.first(decl) == real_candidate || unit_key(keys, decl) == Some(key) {
            return true;
        }
        let Some(origin) = ast
            .instantiated_from(decl)
            .or_else(|| ast.spec_info(decl).map(|(_, info)| info.from))
            .or_else(|| ast.described_template(decl))
        else {
            break;
        };
        if origin == decl {
            break;
        }
        decl = origin;
    }
    false
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(
        args.len(),
        5,
        "usage: read-sites PLAN SAMPLE OLD_CORPUS LOCAL_CORPUS TRANSFORM"
    );
    let plan = Plan::from_bytes(&fs::read(&args[0]).unwrap()).unwrap();
    let sample = fs::read_to_string(&args[1]).unwrap();
    let source = Path::new(&args[3]).join("src/llvm");
    let transform = Transform::from_bytes(&fs::read(&args[4]).unwrap()).unwrap();
    let mut by_observer = BTreeMap::<Digest, Vec<Site<'_>>>::new();
    for (i, line) in sample.lines().skip(1).enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        let [a, b, path, offset, digest, observer] = fields.as_slice() else {
            panic!("bad sample row")
        };
        if *digest != "-" {
            let actual = content_digest(&fs::read(source.join(path)).expect("read sampled input"));
            assert_eq!(actual.to_string(), *digest, "sampled input changed: {path}");
        }
        by_observer
            .entry(Digest::from_hex(observer).unwrap())
            .or_default()
            .push(Site {
                index: i + 1,
                a: Digest::from_hex(a).unwrap(),
                b: Digest::from_hex(b).unwrap(),
                path,
                offset: offset.parse().unwrap(),
                digest,
            });
    }
    let all_readers = std::env::var_os("S6_SITE_ALL_READERS").is_some();
    if all_readers {
        let sites: Vec<_> = by_observer.into_values().flatten().collect();
        by_observer = plan
            .observers
            .iter()
            .map(|observer| (observer.id, sites.clone()))
            .collect();
    }
    for (observer_id, sites) in by_observer {
        let mut observer = plan
            .observers
            .iter()
            .find(|row| row.id == observer_id)
            .unwrap()
            .clone();
        let localise = |value: &[u8]| {
            String::from_utf8_lossy(value)
                .replace(&args[2], &args[3])
                .into_bytes()
        };
        observer.main.path = localise(&observer.main.path);
        observer.command.directory = localise(&observer.command.directory);
        observer.command.argv = observer
            .command
            .argv
            .iter()
            .map(|arg| localise(arg))
            .collect();
        assert_eq!(
            content_digest(&fs::read(std::str::from_utf8(&observer.main.path).unwrap()).unwrap()),
            observer.main.content
        );
        eprintln!(
            "parse {} ({} sites)",
            Path::new(std::str::from_utf8(&observer.main.path).unwrap())
                .file_name()
                .unwrap()
                .display(),
            sites.len()
        );
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (shard, visited) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let refs = &ast.written_refs;
            let subject = |file| {
                unit.real_path(file).map_or_else(Vec::new, |path| {
                    String::from_utf8_lossy(path).replace(&args[3], &args[2]).into_bytes()
                })
            };
            let digest_input = slip_digest::Input { ast, sm, subject_path: &subject, inclusions: unit.inclusions() };
            let mut keys = Keys::new(&digest_input);
            let sought: BTreeMap<_, Vec<_>> = {
                let mut key_map = BTreeMap::<_, Vec<_>>::new();
                for site in &sites { key_map.entry((source.join(site.path), site.offset)).or_default().push(site); }
                key_map
            };
            let mut at_sites = BTreeMap::<WrittenRefId, Vec<_>>::new();
            for (id, row) in refs.iter() {
                if !matches!(row.role, RefRole::Expr | RefRole::Operator) || row.qualifier != RefQualifier::NONE { continue; }
                let Some(found) = refs.found_at_definition(id).filter(|set| set.how == RefLookup::Unqualified) else { continue };
                let Some((file, offset)) = sm.offset_of(sm.expansion_loc(row.range.lo)) else { continue };
                let Some(path) = unit.real_path(file) else { continue };
                let Ok(path) = std::str::from_utf8(path) else { continue };
                let Some(samples) = sought.get(&(Path::new(path).to_owned(), offset)) else { continue };
                let holders = if row.flags & REF_GROUP != 0 { refs.holders(id) } else { row.enclosing.as_slice() };
                let mut holder_keys = BTreeSet::new();
                for &holder in holders {
                    let owner = if row.role == RefRole::Operator { refs.text_owner(holder) } else { holder };
                    let mut current = Some(owner);
                    while let Some(decl) = current {
                        let kind = ast.decls.get(decl).kind();
                        if matches!(kind, DeclKind::Namespace | DeclKind::TranslationUnit) { break; }
                        holder_keys.extend(unit_key(&mut keys, decl));
                        holder_keys.extend(keys.unit_id(decl).ok());
                        current = ast.decls.get(decl).ctx();
                    }
                }
                for candidate in found.decls {
                    let found_decl = ast.shadow_using(candidate.found).unwrap_or(candidate.found);
                    let Some(b) = unit_key(&mut keys, found_decl) else { continue };
                    let routes = refs.pattern_ord_routes(id, candidate.decl).unwrap_or_default();
                    let ord: Vec<_> = routes.iter().filter(|route| route.found == candidate.found && matches!(route.kind, RouteKind::Ordinary { .. })).collect();
                    if ord.is_empty() { continue; }
                    let direct = ord.iter().any(|route| refs.route_udirs(route).is_empty());
                    for site in samples.iter().copied().filter(|site| site.b == b) {
                        at_sites.entry(id).or_default().push((site, candidate.found, holder_keys.contains(&site.a), direct));
                    }
                }
            }
            let mut subst = BTreeMap::<WrittenRefId, Vec<_>>::new();
            for (key, _) in refs.subst_keys() {
                for row in refs.subst_rows(key) {
                    if at_sites.contains_key(&row.entry) { subst.entry(row.entry).or_default().push(row); }
                }
            }
            let mut matched = BTreeSet::new();
            for (id, matches) in at_sites {
                let row = refs.get(id);
                let set = refs.found_at_definition(id).unwrap();
                let specs: Vec<_> = refs.specs_of(id).map(|(_, row)| row).collect();
                let subst = subst.get(&id).map_or(&[][..], Vec::as_slice);
                let macro_tier = match sm.expansion_info(row.range.lo) {
                    None => "file",
                    Some(exp) if exp.kind == ExpansionKind::MacroArg => "argument",
                    Some(_) => "body",
                };
                for (site, candidate, holder, direct) in matches {
                    let mut pick = BTreeSet::new();
                    let mut other = BTreeSet::new();
                    let mut builtin = 0;
                    if row.flags & REF_BUILTIN != 0 { builtin += 1; }
                    if row.flags & REF_DEPENDENT == 0 {
                        if let Some(d) = row.found.or(row.entity) {
                            let name = format!("primary:{:?}:{}", row.how, slip_digest::display_name(ast, d));
                            if matches_pick(ast, &mut keys, d, candidate, site.b) { pick.insert(name); }
                            else { other.insert(name); }
                        }
                    }
                    for spec in &specs {
                        if spec.flags & SPEC_BUILTIN != 0 { builtin += 1; continue; }
                        if let Some(d) = ast.spec_origin(spec) {
                            let how = if spec.how == RefLookup::None { spec.default_how(row) } else { spec.how };
                            let name = format!("spec:{how:?}:{}", slip_digest::display_name(ast, d));
                            if matches_pick(ast, &mut keys, d, candidate, site.b) { pick.insert(name); }
                            else { other.insert(name); }
                        }
                    }
                    for subst in subst {
                        if subst.flags & SPEC_BUILTIN != 0 { builtin += 1; continue; }
                        if let Some(d) = subst.found.or(subst.entity) {
                            let how = if subst.how == RefLookup::None { subst.default_how(row) } else { subst.how };
                            let name = format!("subst:{how:?}:{}", slip_digest::display_name(ast, d));
                            if matches_pick(ast, &mut keys, d, candidate, site.b) { pick.insert(name); }
                            else { other.insert(name); }
                        }
                    }
                    let raw = format!("{}/src/llvm/{}", args[2], site.path);
                    let file_class = transform.ownership.class(raw.as_bytes());
                    println!("row\t{}\t{id:?}\t{:?}\t{macro_tier}\t{file_class:?}\t{}\t{}\t{holder}\t{direct}\t{}\t{}\t{}\t{}\t{builtin}\t{}\t{}\t{}\t{observer_id}",
                        site.index, row.role, row.flags & REF_INEXACT == 0, row.flags & REF_DEPENDENT != 0,
                        set.decls.len(), set.adl(), specs.len(), subst.len(), slip_digest::display_name(ast, candidate),
                        pick.into_iter().collect::<Vec<_>>().join("|"), other.into_iter().collect::<Vec<_>>().join("|"));
                    matched.insert(site.index);
                }
            }
            for site in sites.iter().filter(|_| !all_readers) {
                if !matched.contains(&site.index) {
                    println!("unmatched\t{}\t{}\t{}\t{}", site.index, site.path, site.offset, site.digest);
                }
            }
        }).unwrap();
        assert_eq!(
            shard.outcome.errors, 0,
            "parse diagnostics for {observer_id}"
        );
        assert!(visited.is_some());
    }
}
