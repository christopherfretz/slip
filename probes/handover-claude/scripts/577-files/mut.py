import sys
R='$BUILD/wt/577/crates/slip_refactor/src/relocate/'
M={
'M1_movers_pi':('requalify/mod.rs','world.found_side(e).unwrap_or_else(|| world.side(e)) == Side::Out','world.side(e) == Side::Out'),
'M2_theta_no_template':('requalify/world.rs','|x| ast.prev(x).or_else(|| super::super::specialised_template(ast, x))','|x| ast.prev(x)'),
'M3_no_spec_ties':('blocks.rs','    super::specialisation_outside_ties(unit, keys, &mut ns_cache, &mut file_cache, &mut ties);\n',''),
'M4_no_block_ties':('blocks.rs','    super::block_scope_ties(unit, keys, &mut ns_cache, &mut file_cache, &mut ties)?;\n',''),
'M5_not_transitive':('blocks.rs','                    tied.push(tk);\n',''),
'M6_names_what_stays':('blocks.rs','                    if !basis.is_stay(&tk)? {\n                        let disp = ties','                    {\n                        let disp = ties'),
'M7_no_partial':('mod.rs','None => ast.partial_spec_info(d).map(|(_, info)| info.template),','None => None,'),
'M8_every_place':('mod.rs','if ast.enclosing_namespace(written) == ast.enclosing_namespace(d)\n            || is_syn','if is_syn'),
'M9_instantiations_too':('mod.rs','(info.kind == SpecKind::ExplicitSpecialization).then_some(info.template)','Some(info.template)'),
'M10_movers_name_stayers':('requalify/mod.rs','        if basis.is_stay(&k)? {\n            stayed = true;\n            continue;\n        }\n        if no_unit(ast, e)','        if no_unit(ast, e)'),
}
f,a,b=M[sys.argv[1]]
s=open(R+f).read(); assert s.count(a)==1,(sys.argv[1],s.count(a)); open(R+f,'w').write(s.replace(a,b))
