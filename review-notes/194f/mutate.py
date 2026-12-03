import sys, json
# usage: mutate.py apply NAME | restore NAME
R='/Volumes/AgentWork/slip-helper/slip/.worktrees/review-194f/crates/'
M={
 'K1-plain-arm-unknown': ('slip_kiln/src/openings.rs', "if !entity_inline {\n        WrittenInline::Plain", "if !entity_inline {\n        WrittenInline::Unknown(WRITTEN_INLINE_QUERY)"),
 'K2-inline-arm-plain': ('slip_kiln/src/openings.rs', "} else if first == opening {\n        WrittenInline::Inline", "} else if first == opening {\n        WrittenInline::Plain"),
 'K3-unknown-arm-plain': ('slip_kiln/src/openings.rs', "} else {\n        WrittenInline::Unknown(WRITTEN_INLINE_QUERY)\n    }\n}", "} else {\n        WrittenInline::Plain\n    }\n}"),
 'K4-unknown-arm-inline': ('slip_kiln/src/openings.rs', "} else {\n        WrittenInline::Unknown(WRITTEN_INLINE_QUERY)\n    }\n}", "} else {\n        WrittenInline::Inline\n    }\n}"),
 'G1-i1h-guard-blocks': ('slip_refactor/src/relocate/blocks.rs', "&& (multi_read.contains(open_file)", "&& false && (multi_read.contains(open_file)"),
 'G2-i1h-guard-wrap-1b': ('slip_refactor/src/relocate/wrap.rs', "|| multi_read.contains(open_file)\n            || owned_def_at.is_some_and(|(df, _, _)| multi_read.contains(df))", ""),
 'E1a-fixe-moverless-pins': ('slip_refactor/src/relocate/wrap.rs', "    if let Some((path, off)) = land.root_at.as_ref() {\n        for k in basis_root_movers", "    if movers.is_empty() && let Some((path, off)) = land.root_at.as_ref() {\n        for k in basis_root_movers"),
 'E1c-fixe-1c-local-movers': ('slip_refactor/src/relocate/wrap.rs', "} else if let Some((path, off)) = lands[i].root_at.as_ref() {", "} else if false && let Some((path, off)) = lands[i].root_at.as_ref() {"),
 'W2-pin-none': ('slip_refactor/src/relocate/blocks.rs', "let pins: Vec<Digest> = pins.into_iter().collect();\n                builder.push_refuse(\n                    anc_file,\n                    anc_lo,\n                    anc_hi,\n                    Reason::NestedOpening,", "let pins: Vec<Digest> = pins.into_iter().collect();\n                let pins: Vec<Digest> = { let _ = pins; Vec::new() };\n                builder.push_refuse(\n                    anc_file,\n                    anc_lo,\n                    anc_hi,\n                    Reason::NestedOpening,"),
 'ME7-kind41-first-root': ('slip_reduce/src/fold.rs', "        if !root_movers.is_empty() {\n            ext_map", "        root_movers.truncate(1);\n        if !root_movers.is_empty() {\n            ext_map"),
 'N3-not-plain-to-macro-body': ('slip_refactor/src/relocate/blocks.rs', "BlockRefusalKind::MacroBody if file_written => Reason::NotPlain,", "BlockRefusalKind::MacroBody if file_written => Reason::MacroBody,"),
}

M['R1-multiread-fail-open']=('slip_refactor/src/relocate/mod.rs', "        if incs.incomplete {\n            return MultiRead { files: None };\n        }\n", "")
M['R2-blocks-guard-ignores-macro-def-file']=('slip_refactor/src/relocate/blocks.rs', "                || owned_def.is_some_and(|(df, _, _)| multi_read.contains(df)))", ")")
M['R3-multiread-drops-imported']=('slip_refactor/src/relocate/mod.rs', "                    | slip_kiln::inclusions::InclusionOutcome::Imported\n", "")
M['FIXP1']=('slip_refactor/src/relocate/wrap.rs', "                let mut lands_acme = !movers.is_empty();\n                if movers.is_empty() {", "                let mut lands_acme = !movers.is_empty();\n                if !movers.is_empty() {\n                    let land =\n                        opening_landing(ast, sm, rule, d, &mut ns_cache, &mut file_cache, basis)?;\n                    if let Some((path, off)) = land.root_at.as_ref() {\n                        for k in basis_root_movers(basis, path, *off)? {\n                            movers.entry(k).or_insert_with(|| format!(\"{k}\"));\n                        }\n                    }\n                }\n                if movers.is_empty() {")
op,name=sys.argv[1],sys.argv[2]
if op=='list':
    print('\n'.join(M)); sys.exit()
f,old,new=M[name]
p=R+f
bak='/Volumes/AgentWork/slip-helper/.build/review-194/f/mut/'+f.replace('/','_')+'.bak'
if op=='apply':
    s=open(p).read()
    assert s.count(old)==1,(name,s.count(old))
    open(bak,'w').write(s)
    open(p,'w').write(s.replace(old,new))
else:
    open(p,'w').write(open(bak).read())
