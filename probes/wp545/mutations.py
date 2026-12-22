"""Isolated WP-545 coverage mutations. Run at the clean checkout root with python3 probes/wp545/mutations.py."""
import os, resource, re, subprocess as sp, time
from pathlib import Path
import tempfile
out=Path(tempfile.mkdtemp(prefix='wp545-'))
print('Logs', out, flush=True)
out.mkdir(exist_ok=True)
cov=Path('crates/slip_verify/src/run/coverage.rs')
run=Path('crates/slip_verify/src/run.rs')
cli=Path('crates/slip_cli/src/verify_cmd.rs')
def invoke(name,cmd,expect=101):
    t=time.monotonic()
    prev=resource.getrusage(resource.RUSAGE_CHILDREN)
    log=out/(name+'.log')
    with log.open('w') as f:
        r=sp.run(['bash','-c','cargo '+cmd],stdout=f,stderr=sp.STDOUT)
    a=resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu=a.ru_utime+a.ru_stime-prev.ru_utime-prev.ru_stime
    s=log.read_text()
    failed=re.findall(r'^test (\S+) \.\.\. FAILED$',s,re.M)
    with (out/'mutants').open('a') as f:
        print(name,r.returncode,round(cpu,2),round(time.monotonic()-t,2),*failed,file=f)
    print(name,r.returncode,len(failed),flush=True)
    assert r.returncode==expect and (expect==0 or failed),log
def trial(name, changes, cli_test=False):
    orig={p:p.read_text() for p,_,_ in changes}
    try:
        for p,old,new in changes:
            s=p.read_text()
            assert s.count(old)==1,(name,old)
            p.write_text(s.replace(old,new))
        invoke(name,('test -p slip_cli --test rename --test verify --no-fail-fast' if cli_test else 'test -p slip_verify --test agreement')+' -- wp545')
    finally:
        for p,s in orig.items():p.write_text(s)
assert not sp.check_output(['git','status','--porcelain'])
(out/'mutants').write_text('')
trial('ok',[(run,'&& matches!(entry.state, State::Verified | State::Mismatch)\n            && let (Some(overlay)', '&& post.is_some_and(|s| s.outcome.status==Status::Ok)\n            && let (Some(overlay)')])
trial('digest',[(cov,'&& file.post.content == input.content','')])
trial('size',[(cov,'&& file.post.size == input.size','')])
trial('alias',[(cov,'overlay.find(&input.path) {','overlay.find(&input.path).or_else(|| overlay.files.iter().position(|f| self.ids.get(&f.path).is_some_and(|id| Some(id)==self.ids.get(&input.path)))) {')])
trial('main',[(cov,' || id.is_some_and(|i| main_ids.contains(i))','')])
trial('missing_main',[(cov,'missing_id || id.is_none()', 'missing_id')])
trial('missing_file',[(cov,'missing_id || id.is_none()', 'id.is_none()')])
trial('tree',[(cov,'Some("tree_image")','None')])
trial('global',[(cov,'!result.unverified.is_empty()', 'result.unverified.contains(&gap.main)')])
trial('mismatch',[(run,'&& matches!(entry.state, State::Verified | State::Mismatch)\n            && let (Some(overlay)', '&& entry.state == State::Verified\n            && let (Some(overlay)')])
# Resurrect coverage from actual map reads on standalone verification.
trial('map',[(cov,'    pub fn allowances(','''    pub fn cover_map(&mut self, pre: &Shard) {
        if let Some(o) = &self.overlay {
            for f in pre.inputs.iter().flatten() {
                self.allowances.covered.extend(o.overlay.find(&f.path));
            }
        }
    }
    pub fn allowances('''),(cli,'            report.record_residue_inputs(&o.id, pre);','            if pre.outcome.status==Status::Ok {report.cover_map(pre);}\n            report.record_residue_inputs(&o.id, pre);')],True)
# Hide every edit not read by a gap. This deliberately restores partial-input dependence.
trial('gap_reads',[(cov,'    pub fn allowances(','''    pub fn narrow(&mut self, pre: &Shard) {
        if let Some(o) = &self.overlay {
            for (i,f) in o.overlay.files.iter().enumerate() {
                if !pre.inputs.iter().flatten().any(|r| r.path==f.path) {
                    self.allowances.covered.insert(i);
                }
            }
        }
    }
    pub fn allowances('''),(cli,'                report.add_gap(', '                report.narrow(pre);\n                report.add_gap(')],True)
invoke('restored','test -p slip_verify -p slip_cli --test agreement --test conclude --test rename --test verify --no-fail-fast -- wp545 --nocapture',0)
