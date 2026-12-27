# Applies one mutant at a time to the tree, builds the test, runs all cases, restores the file.
import subprocess,re,sys,shutil,os
from concurrent.futures import ThreadPoolExecutor
NAMES=re.findall(r'\("(wp758_\w+)", \w+\),',open('$BUILD/wt/758/crates/slip_cli/tests/wp758_lost_reader.rs').read()); assert len(NAMES)==21
B='$BUILD/wt/758/crates/'; C=B+'slip_cli/src/migrate_run'
M=[
('worse-step: the search reads the loss as a rejection and the result stands',[(C+'.rs',"""                && a.judged_control
                && judge_driver.readers.hold(lost_before""","""                && a.judged_control
                && false
                && judge_driver.readers.hold(lost_before"""),(C+'/sweep/control/compare.rs',"if self.driver.readers.len() > lost {","if false && self.driver.readers.len() > lost {")]),
('search goes on after a loss, hold kept',[(C+'/sweep/control/compare.rs',"if self.driver.readers.len() > lost {","if false && self.driver.readers.len() > lost {")]),
('files: only the main file is held',[(C+'/lost_readers.rs',"for file in shard.inputs.iter().flatten() {","for file in shard.inputs.iter().flatten().take(1) {")]),
('files: nothing is read-only',[(C+'/lost_readers.rs',"            readonly.extend(files.iter().cloned());\n","")]),
('exit 0: engine',[(C+'.rs',"        if driver.readers.is_empty() {\n            return code;","        if driver.readers.is_empty() || a.judged_control {\n            return code;")]),
('exit 0: ladders',[(C+'.rs',"        if driver.readers.is_empty() {\n            return code;","        if driver.readers.is_empty() || (a.site_ladders && !a.judged_control) {\n            return code;")]),
('exit 0: ordinary',[(C+'.rs',"        if driver.readers.is_empty() {\n            return code;","        if driver.readers.is_empty() || (!a.site_ladders && !a.judged_control) {\n            return code;")]),
('exit 1 kept',[(C+'.rs',"status::OK | status::FINDINGS => status::INCOMPLETE","status::OK => status::INCOMPLETE")]),
('naming: no message',[(C+'.rs',"        driver.readers.report(err);\n","")]),
('naming: not in the summary',[(C+'.rs',"last.readers_lost = Some(judge_driver.readers.json());","last.readers_lost = None;")]),
('naming: not on the last line',[(C+'.rs',"    share.push_str(&judge_driver.readers.line());\n","")]),
('naming: census reason',[(C+'/lost_readers.rs',"                arm: REASON.to_owned(),",'                arm: "pin".to_owned(),')]),
('reduction reads a failed shard as T(0)',[(B+'slip_reduce/src/pass1.rs',"shard.outcome.status == Status::Failed {\n        ObservedImage::Absent","shard.outcome.status == Status::Failed && false {\n        ObservedImage::Absent")]),
('held answer keeps the wider list',[(C+'/placement.rs',"            answer.names.clone_from(&prepared.names);","            let _ = answer;")]),
('figures: declarations still counted',[(C+'/lost_readers.rs',"            table.partial = true;","            let _ = table;")]),
('the pool decides by the text',[(B+'slip_exec/src/pool.rs',"Finish::Failed { panicked: true, .. } => Some","Finish::Failed { message, .. } if message.starts_with(\"panicked: \") => Some")]),
('a panic is an answer',[(B+'slip_exec/src/pool.rs',"Finish::Failed { panicked: true, .. } => Some","Finish::Failed { panicked: true, .. } if false => Some")]),
('only a panic outside the parse (no typed parse panic)',[(B+'slip_cli/src/worker.rs',"ParseFailure::Panicked(message) => raise_caught_panic(message)","ParseFailure::Panicked(message) => message")]),
('every parse error is a panic',[(B+'slip_cli/src/worker.rs',"ParseFailure::Other(message) => message","ParseFailure::Other(message) => raise_caught_panic(message)")]),
]
only=sys.argv[1:]
for n,(name,edits) in enumerate(M):
  if only and str(n) not in only: continue
  keep={}
  for p,a,b in edits:
    s=open(p).read(); keep.setdefault(p,s)
    assert s.count(a)==1,(name,p,s.count(a))
    open(p,'w').write(s.replace(a,b))
  try:
    q=subprocess.run(['bash','$BUILD/758-scratch/bld.sh',f'M{n}'],capture_output=True,text=True)
    if q.returncode: print(n,name,'BUILD FAILED',q.stdout[-300:],flush=True); continue
  finally:
    for p,s in keep.items(): open(p,'w').write(s)
  exe=f'$BUILD/758-scratch/slip-hookM{n}'
  def case(c): return subprocess.run([exe,c],cwd=B+'slip_cli',capture_output=True,text=True).returncode
  with ThreadPoolExecutor(4) as x: red=[c for c,rc in zip(NAMES,x.map(case,NAMES)) if rc]
  os.remove(exe)
  print(n,name,'KILLED' if red else 'SURVIVED',len(red),red,flush=True)
open('$BUILD/758-scratch/slip.path','w').write('$BUILD/758-scratch/slip-hook11')
