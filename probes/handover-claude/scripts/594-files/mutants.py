# Apply one mutant at a time, run the tests that must catch it, restore the file.
import subprocess,sys,re
W='$BUILD/wt/594/crates/'
M='slip_refactor/src/relocate/members.rs'; B='slip_refactor/src/relocate/body.rs'; O='slip_refactor/src/relocate/macro_openings.rs'
L=[
('offset',M,'''        let (first, index) = component(c);
        innermost[&first] == index
    });''','''        let (first, index) = component(c);
        innermost[&first] == index
    });
    let mut seen = std::collections::HashSet::new();
    candidates.reverse();
    candidates.retain(|c| seen.insert((c.incl, c.open_offset)));'''),
('no_component',M,'        innermost[&first] == index\n','        innermost[&first] == index || true\n'),
('outermost',M,'*last = index.max(*last);','*last = index.min(*last);'),
('unsorted',M,'    candidates.sort_by_key(|c| (c.incl, c.open_offset));\n','    candidates.reverse();\n'),
('counts',M,'r.component = (def.component_index.into(), def.component_count.into());','r.component = (0, u64::from(def.component_count > 0));'),
('body_lo',M,'                op.body_lo = op.body_lo.min(body_lo);\n',''),
('body_hi',M,'                op.body_hi = op.body_hi.max(body_hi);\n',''),
('close',M,'                op.close_offset = op.close_offset.max(cand.close_offset);\n',''),
('arg_range',M,'let (open_offset, close_offset) = if whole_macro_invocation {','let (open_offset, close_offset) = if whole_macro_invocation && false {'),
('arg_open',M,'(open_offset.min(brace_lo), close_offset.max(brace_hi))','(open_offset, close_offset.max(brace_hi))'),
('arg_close',M,'(open_offset.min(brace_lo), close_offset.max(brace_hi))','(open_offset.min(brace_lo), close_offset)'),
('role_open',M,'    role.open = open_offset;\n    let Some(file_path)','    let Some(file_path)'),
('by_span',M,'.filter(|_| ext.full.lo.is_macro())','.filter(|_| false)'),
('any_decl',M,'.filter(|_| ext.full.lo.is_macro())','.filter(|_| true)'),
('any_body',M,'c.incl == entry_key && c.body_lo <= mlo && mhi <= c.body_hi','c.incl == entry_key'),
('any_incl',M,'c.incl == entry_key && c.body_lo <= mlo && mhi <= c.body_hi','c.body_lo <= mlo && mhi <= c.body_hi'),
('body_row',B,'            row.offset = open;\n','            let _ = open;\n'),
('kind36',O,'            let lo = opens.get(&def.decl).copied().unwrap_or(lo);\n',''),
]
want=sys.argv[1:]
FAST='migrate_run' 
def run(c):
    r=subprocess.run(['bash','-c','. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/594 RUST_TEST_THREADS=6; cd $BUILD/wt/594; '+c],capture_output=True,text=True)
    o=r.stdout+r.stderr
    return re.findall(r'^test (\S+) \.\.\. FAILED',o,re.M), 'could not compile' in o, o
for n,f,a,b in L:
    if want and n not in want: continue
    s=open(W+f).read(); assert s.count(a)==1,(n,s.count(a))
    try:
        open(W+f,'w').write(s.replace(a,b))
        t,bad,o=run('bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run wp594')
        print(n,'COMPILE' if bad else 'wp594:',[x.split('::')[-1] for x in t],flush=True)
        if bad: print('\n'.join(l for l in o.splitlines() if l.startswith('error'))[:600])
        elif not t:
            t,bad,o=run('bash $BUILD/heavy.sh cargo test -p slip_refactor --no-fail-fast')
            print(n,'  slip_refactor:',len(t),t[:8],flush=True)
    finally: open(W+f,'w').write(s)
