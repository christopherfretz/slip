# mut.py <worktree> [names | check]: one mutant at a time; builds, runs the unit tests and the quick programs of wp794; prints what fails.
# `check` only says which patterns still match the tree (no build). It reverts all of crates/ in the worktree: use one of its own.
# TARGET=<cargo target dir> OUT=<directory for the logs>; $BUILD/heavy.sh (the queue for builds) is used if it is there.
import subprocess,sys,os,re
W=sys.argv[1]; only=sys.argv[2:]; S='crates/slip_cli/src/'
sec,pub,jud=S+'migrate_run/second.rs',S+'migrate_run/publication.rs',S+'migrate_run/judge.rs'; cmp,nam,vj=S+'emitted/compare.rs',S+'emitted/names.rs',S+'verify_job.rs'
out,mig='crates/slip_verify/src/outcome.rs','crates/slip_verify/src/run/migration.rs'
M={
'judge-off':[(pub,'            .filter(|o| o.tier == Tier::NotAccepted)\n            .map(|o| o.observer)','            .filter(|o| o.tier == Tier::NotAccepted && !undecided.contains_key(&o.observer))\n            .map(|o| o.observer)')],
'judge-unable-missing':[(sec,'Answer::NotCompiled { compiler } => Err(format!("{compiler} is not on this machine")),','Answer::NotCompiled { .. } => Ok(Self(reader)),')],
'judge-refuses':[(sec,'Answer::Refused { why, .. } => Err(why.clone()),\n        }','Answer::Refused { .. } => Ok(Self(reader)),\n        }')],
'nothing-moved':[(sec,'Answer::Same(same) if same.moved == 0 =>','Answer::Same(same) if same.moved == u64::MAX =>')],
'on-trust':[(sec,'Answer::Same(Same { trusted: Some(why), .. }) =>','Answer::Same(Same { trusted: Some(why), moved: 0, .. }) =>')],
'open-world':[(sec,'    basis.plan.closed_world\n}','    basis.plan.closed_world || true\n}')],
'option-releases':[(sec,'if self.released.contains(observer) && !undecided {','if self.released.contains(observer) {'),(sec,'let option = (!doubt.refusal.undecided).then_some(option);','let option = Some(option);')],
'old-answer-stands':[(sec,'            said.answers.remove(&reader);\n','')],
'gate-asks-once':[(jud,'                    && self.images.undecided(id).all(decided)\n',''),(jud,'let decided = |(reader','let _decided = |(reader')],
'rows-differ':[(out,'            && same_units(&key, pre.groups, post.groups);','            && !f.kind.name().is_empty();')],
'causes-differ':[(out,'            && p.causes == q.causes\n','')],
'choices-differ':[(out,'            && p.choices == q.choices\n','')],
'recorded-part':[(vj,'if comparison.recorded_part_differs == 0\n            && let Some(value)','if let Some(value)'),(mig,'entry.recorded == 0 && ','')],
'one-side-decided':[(out,'let (p, q) = (facts_of(pre.keys, &key)?, facts_of(post.keys, &key)?);','let (Some(p), Some(q)) = (facts_of(pre.keys, &key), facts_of(post.keys, &key)) else { continue };')],
'another-finding':[(out,'        if !undecided || !keys.insert(key) {\n            return None;\n        }','        if !undecided || !keys.insert(key) {\n            continue;\n        }')],
'not-whole':[(out,'    if !whole(pre) || !whole(post) {\n        return None;\n    }\n    let mut sides','    let _ = whole;\n    let mut sides')],
'length-anywhere':[(cmp,'            self.alone.extend(numbers_alone(a, b));','            let _ = numbers_alone(a, b);')],
'text-anyhow':[(cmp,'if out.trusted.is_none() && !moved.explains(&pair.0, &pair.1)','if out.trusted.is_none() && moved.explains(&pair.0, &pair.1) && false')],
'names-by-text':[(cmp,'        && let Some(name) = doubtful_name(&before, &after, moved)\n','        && let Some(name) = doubtful_name(&before, &after, moved).filter(String::is_empty)\n')],
}
# f.kind has no name(): keep the mutant simple
M['rows-differ']=[(out,'            && same_units(&key, pre.groups, post.groups);','            && !pre.groups.is_empty();')]
HERE=os.path.dirname(os.path.abspath(__file__)); exec(open(HERE+'/mutadd.py').read())
OUT=os.environ.get('OUT',HERE)
env=dict(os.environ,CARGO_TARGET_DIR=os.environ.get('TARGET','$BUILD/target/794m'))
def sh(c,**k):
    if not os.path.exists('$BUILD/heavy.sh'): c=c.replace('bash $BUILD/heavy.sh ','')
    return subprocess.run(c,shell=True,cwd=W,env=env,capture_output=True,text=True,executable='/bin/bash',**k)
def bins(o): return re.findall(r'Executable .*?\((\S+?)\)',o)
M={'none':[],**M}
if only==['check']:
    for n,es in M.items():
        for f,a,b in es:
            c=open(W+'/'+f).read().count(a)
            if c!=1: print(n,f.split('/')[-1],'matches',c)
    print(len(M)-1,'mutants checked'); sys.exit()
SLOW='library kept_directive cured nobody_emits'.split()
for n,es in M.items():
    if only and n not in only: continue
    sh('git checkout -q -- crates')
    for f,a,b in es:
        p=W+'/'+f; s=open(p).read(); assert s.count(a)==1,(n,f,s.count(a)); open(p,'w').write(s.replace(a,b))
    r=sh('bash $BUILD/heavy.sh cargo test -p slip_verify --test outcome --test run --no-run && bash $BUILD/heavy.sh cargo test -p slip_cli --lib --bin slip --test args --test migrate_run --no-run')
    if r.returncode: print(n,'BUILD FAILED',[l for l in r.stderr.split('\n') if l.startswith('error')][:3],flush=True); continue
    bad=[]; ran=0
    def go(b,flt):
        global ran
        d=W+'/crates/'+('slip_verify' if '/outcome-' in b or '/run-' in b else 'slip_cli')
        t=sh(f'cd {d}; bash $BUILD/heavy.sh {b} --test-threads 4 {flt}')
        ran+=sum(map(int,re.findall(r'(\d+) passed',t.stdout)))+sum(map(int,re.findall(r'; (\d+) failed',t.stdout)))
        if 'test result' not in t.stdout: print(n,'NO RESULT',b,t.stderr[-300:],flush=True)
        bad.extend(re.findall(r'^test (\S+) \.\.\. FAILED',t.stdout,re.M))
        open(OUT+'/out-'+n+'.log','a').write(t.stdout)
    bs=bins(r.stderr); mr=[b for b in bs if '/migrate_run-' in b][0]
    for b in bs:
        if b==mr or '/slip-' in b: continue
        go(b,'emitted migrate_run wp794 wp713' if '/slip_cli-' in b else 'wp794 wp713 wp571')
    go(mr,'wp794 '+' '.join('--skip '+x for x in SLOW))
    if not bad or n=='none': go(mr,'library_holds kept_directive cured nobody_emits emitted_images:: emitted_unlisted:: wp438 wp713')
    print(n,f'({ran} ran)','KILLED by '+' '.join(x.split('::')[-1] for x in bad) if bad else ('passes' if n=='none' else 'SURVIVED'),flush=True)
sh('git checkout -q -- crates'); print('end',flush=True)
