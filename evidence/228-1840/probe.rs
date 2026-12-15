use slip_kiln::kiln::{
    definition_lookup::{DeclIdentityMove, NamespaceRename, decl_identity_key},
    linkage::DependencyMatches,
};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use std::collections::BTreeMap;
fn main() {
    for arg in std::env::args().skip(1) {
        let file = std::path::Path::new(&arg).canonicalize().unwrap();
        let root = file.parent().unwrap();
        let observer = Observer {
            id: Digest([0; 32]),
            command: Command {
                directory: root.as_os_str().as_encoded_bytes().to_vec(),
                argv: [
                    &std::env::var("CLANGXX").unwrap(),
                    "-std=c++20",
                    &format!("-I{}", std::env::var("LLVM_INCLUDE").unwrap()),
                    "-c",
                    file.file_name().unwrap().to_str().unwrap(),
                ]
                .iter()
                .map(|s| s.as_bytes().to_vec())
                .collect(),
                env: vec![],
            },
            language: Language::Cxx,
            main: FileRef {
                path: file.as_os_str().as_encoded_bytes().to_vec(),
                size: 0,
                content: Digest([0; 32]),
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let mut opts = ParseOptions::default();
        opts.linkage = true;
        opts.written = true;
        opts.pp_record = true;
        let (shard, ran) = parse_observer_with(&observer, Phase::Map, 0, opts, |unit| {
            let ast = unit.ast();
            let movement = DeclIdentityMove::new(
                ast,
                unit.sm(),
                NamespaceRename {
                    from: &["legacy"],
                    to: &["acme"],
                },
                &[],
                &[],
            )
            .unwrap();
            for (kind, m) in [("eager", None), ("selective", Some(&movement))] {
                let tu = unit.linkage_names(m).unwrap();
                let partial = match tu.symbols_depending_on(&[]) {
                    DependencyMatches::Partial { undetermined, .. } => undetermined.len(),
                    _ => 0,
                };
                let mut bins = BTreeMap::new();
                let keys: Vec<_> = tu
                    .entities
                    .iter()
                    .filter(|e| e.qualified_name.as_ref() == "legacy::value")
                    .filter_map(|e| decl_identity_key(ast, unit.sm(), e.decl, None))
                    .collect();
                let views: Vec<&[u8]> = keys.iter().map(AsRef::as_ref).collect();
                for u in tu.undetermined() {
                    let e = &tu.entities[u.entity];
                    let subject = if let Some(s) = u.symbol {format!("symbol-{s}")} else {"entity".to_string()};
                    let orig = u.original_keys.may_depend_on(&[]);
                    let proj = u.projected_keys.may_depend_on(&[]);
                    let symbols = match &e.symbols {
                        Ok(v) => format!("exact({})",v.len()),
                        Err(why)=>format!("missing({why:?})"),
                    };
                    let variant = u.symbol.and_then(|s|e.symbols.as_ref().ok()?.get(s)).map(|s|format!("{:?}",s.variant)).unwrap_or_else(||"-".to_owned());
                    println!("AUDIT\t{arg}\t{kind}\t{}\t{subject}\t{orig}\t{proj}\t{symbols}\t{:?}\t{:?}\t{variant}\t{}\t{:?}",u.entity,u.cause,e.kind,e.qualified_name,e.location);
                }
                let bounds: BTreeMap<_, _> = tu
                    .undetermined()
                    .iter()
                    .filter(|u| u.symbol.is_none())
                    .map(|u| (u.entity, u))
                    .collect();
                for (idx, entity) in tu.entities.iter().enumerate() {
                    let missing = match &entity.symbols {
                        Err(why) => Some(format!("{why:?}")),
                        Ok(s) if !s.is_empty() && entity.key.is_none() => Some("no-key".into()),
                        Ok(s)
                            if !s.is_empty()
                                && decl_identity_key(ast, unit.sm(), entity.decl, None)
                                    .is_none() =>
                        {
                            Some("no-original".into())
                        }
                        Ok(_) => None,
                    };
                    if let Some(why) = missing {
                        let status = if let Some(u) = bounds.get(&idx) {
                            let certified = !u.original_keys.may_depend_on(&[]);
                            let separate =
                                views.len() == 1 && !u.original_keys.may_depend_on(&views);
                            format!(
                                "cert={certified} separate={separate} names={} keys={}",
                                u.original_names.is_some(),
                                views.len()
                            )
                        } else {
                            "no-row".to_string()
                        };
                        println!("BOUND\t{arg}\t{kind}\t{}\t{status}", entity.qualified_name);
                        let parent = ast
                            .semantic_parent(entity.decl)
                            .map(|d| ast.decls.get(d).kind());
                        *bins
                            .entry((why.clone(), format!("{:?}", parent)))
                            .or_insert(0) += 1;
                        println!(
                            "ROW\t{arg}\t{kind}\t{why}\t{:?}\t{:?}\t{}\t{:?}\t{:?}",
                            entity.kind,
                            parent,
                            entity.qualified_name,
                            entity.location,
                            entity.emission
                        );
                    }
                }
                println!(
                    "TOTAL\t{arg}\t{kind}\t{}\t{partial}\t{bins:?}",
                    tu.entities.len()
                );
            }
        })
        .unwrap();
        println!("DONE\t{arg}\t{:?}\t{:?}", shard.outcome, ran);
    }
}
