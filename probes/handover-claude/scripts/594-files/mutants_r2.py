# Round 2: apply one mutant at a time, build, run the tests that must catch it here, restore the file.
import subprocess,sys,re
W='$BUILD/wt/594/crates/'
M='slip_refactor/src/relocate/members.rs'; B='slip_refactor/src/relocate/body.rs'; R='slip_reduce/src/fold/body.rs'; D='slip_cli/src/migrate_run/driver.rs'
RANGE='''        let inner = span
            .and_then(|_| enclosing_candidate(ast, raw_d, &cand_of_decl))
            .filter(|&i| candidates[i].incl == entry_key);
'''
FALL='''        let inner = span.and_then(|(_, mlo, mhi)| {
            enclosing_candidate(ast, raw_d, &cand_of_decl)
                .filter(|&i| candidates[i].incl == entry_key)
                .or_else(|| innermost_opening(file_openings.get(&entry_key)?, mlo, mhi, pp_barrier_checks))
        });
'''
L=[
('m8_fallback',M,RANGE,FALL,'cli','wp594_text wp594_an_argument'),
('any_inclusion',M,RANGE,RANGE.replace('candidates[i].incl == entry_key','{ let _ = i; true }'),'cli','wp594_an_instantiation_in_a_file'),
('m13_every_use',B,'        if matches!(row.delivery, Delivery::Opening(_))\n            && let Fate','        if let Fate','ref','wp594'),
('m15_index',M,'r.component = (def.component_index.into(), def.component_count.into());','r.component = (0, def.component_count.into());','ref','wp594'),
('count_offset',R,'(row.invocation.clone(), row.line, row.column)','(row.invocation.clone(), row.offset, 0)','cli','wp594_one_invocation'),
('count_line',R,'(row.invocation.clone(), row.line, row.column)','(row.invocation.clone(), row.line, 0)','cli','wp594_one_invocation'),
]
want=sys.argv[1:]
for n,f,a,b,k,t in L:
    if want and n not in want: continue
    s=open(W+f).read(); assert s.count(a)==1,(n,s.count(a))
    try:
        open(W+f,'w').write(s.replace(a,b))
        c='bash $BUILD/594-scratch/direct.sh 2 '+t if k=='cli' else 'bash $BUILD/594-scratch/ref.sh '+t
        r=subprocess.run(['bash','-c',c],capture_output=True,text=True); o=r.stdout+r.stderr
        print(n,'FAILED:',sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',o,re.M))),re.findall(r'^test result.*',o,re.M),'' if 'test result' in o else o[-900:],flush=True)
        for l in re.findall(r'(?:left|right): .*',o)[:4]: print('    ',l[:200],flush=True)
    finally: open(W+f,'w').write(s)
