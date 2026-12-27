# mut.py <name...>: apply each mutant in $BUILD/wt/tokdefm, build, run unit tests + original_text + programs
import subprocess,sys,os,re
W='$BUILD/wt/tokdefm/'; S=W+'crates/slip_cli/src/migrate_run/'
SE=S+'protocol/search.rs'; C=S+'sweep/control.rs'; P=S+'sweep/control/proposals.rs'; L=S+'sweep/ledger.rs'; LA=W+'crates/slip_reduce/src/ladder.rs'
M={
'base':[],
'M1-again':[(C,'if self.p.trace.originals_tried {','if false {')],
'M2-split':[(SE,'''            trial.declined = Some(why);
''','''            trial.declined = Some(why);
            for unit in &batch {
                if let Some(image) = self.driver.project(control, std::slice::from_ref(unit))? {
                    let id = self.driver.identity(&image);
                    if id != control.id && id != advertised { self.judgment(&image, id)?; }
                }
            }
''')],
'M3-harm':[(SE,'trial.regressed.is_empty() && !trial.improved.is_empty()','!trial.improved.is_empty()')],
'M3b-cure':[(SE,'trial.regressed.is_empty() && !trial.improved.is_empty()','trial.regressed.is_empty()')],
'M4-base':[(LA,'*rung != Rung::Base && refuted(rung)','refuted(rung)')],
'M5-memory':[(C,'(!p.withhold_refuted()).then_some(first_id)','Some(first_id)')],
'M6-first':[(P,'directive(table, at) || last && !opening(table, at)','directive(table, at) || !opening(table, at)')],
'M8-directive':[(P,'!directive(table, at) && !opening(table, at)','!opening(table, at)')],
'N1-opening-memory':[(P,'!directive(table, at) && !opening(table, at)','!directive(table, at)')],
'N2-opening-last':[(P,'last && !opening(table, at)','last')],
'N3-slot':[(P,'else { return !directive(table, at) }','else { return false }')],
'N4-body':[(P,'        || body.is_some_and(','        || false && body.is_some_and(')],

'M10-id':[(C,'(!p.withhold_refuted()).then_some(first_id)','{ p.withhold_refuted(); Some(first_id) }')],
'M11-order':[(C,'''        self.p.remember_refuted(self.context.table, &c.judgment.evidence.failures);
        if self.p.trace.originals_tried {
            return Ok(Vec::new());
        }
''','''        if self.p.trace.originals_tried {
            return Ok(Vec::new());
        }
        self.p.remember_refuted(self.context.table, &c.judgment.evidence.failures);
''')],
'M14-last':[(SE,'self.out.judgments + 1 >= self.budget','self.spent()')],
'M15-search':[(S+'sweep/control/stay.rs','json_u64(result.last_judgments)','json_u64(0)')],
'M7-guard':[(C,'if image.is_some_and(|image| !image.unchanged) {','if image.is_some() {')],
'M12-disagree':[(SE,'if better && !self.contradicted {','if better {')],
'M13-reset':[(LA,'''        ladder.current = before;
        if before == ladder.rungs.len() {
            ladder.reset();
        }''','''        ladder.current = before.min(ladder.rungs.len() - 1);''')],
}
env=dict(os.environ,CARGO_TARGET_DIR='$BUILD/target/tokdefm')
for n in sys.argv[1:]:
    subprocess.run(['git','checkout','-q','--','crates'],cwd=W,check=True)
    for f,a,b in M[n]:
        s=open(f).read(); assert s.count(a)==1,(n,s.count(a)); open(f,'w').write(s.replace(a,b))
    o=f'$BUILD/tokdef/mut-{n}'; os.makedirs(o,exist_ok=True)
    r=subprocess.run('. $ENV_FILE; bash $BUILD/heavy.sh cargo test --locked -p slip_cli -p slip_reduce --no-run --lib --bins --test migrate_run',shell=True,executable='/bin/bash',cwd=W,env=env,capture_output=True,text=True)
    open(o+'$BUILD','w').write(r.stderr)
    if r.returncode: print(n,'BUILD FAILED',[l for l in r.stderr.split('\n') if l.startswith('error')][:3],flush=True); continue
    ex=re.findall(r'\(($BUILD/target/tokdefm/debug/deps/(\w+)-\w+)\)',r.stderr); dead=[]
    for p,k in ex:
        a=[p,'--test-threads=4']+(['original_text','wp584_limit_a_name_that_a_macro'] if k=='migrate_run' else []); cw=W+'crates/'+('slip_reduce' if k=='slip_reduce' else 'slip_cli')
        q=subprocess.run('. $ENV_FILE; '+' '.join(a),shell=True,executable='/bin/bash',cwd=cw,capture_output=True,text=True)
        open(f'{o}/{k}','w').write(q.stdout+q.stderr); dead+=[re.sub('^.*::','',t) for t in re.findall(r'^test (\S+) \.\.\. FAILED',q.stdout,re.M)]
    subprocess.run(['cp','$BUILD/target/tokdefm/debug/slip',o+'/slip'])
    print(n,'KILLED by' if dead else 'SURVIVED',dead,flush=True)
subprocess.run(['git','checkout','-q','--','crates'],cwd=W,check=True)
