# the old behaviour: publish without an image that verify read (removed function and branch back, hook and test kept)
import subprocess,re
W='$BUILD/wt/472f/'; F='crates/slip_cli/src/migrate_run.rs'
new=open(W+F).read()
old=subprocess.run(['git','show','c8c8ffd207:'+F],cwd=W,capture_output=True,text=True,check=True).stdout
a='    let judged = final_judged.as_ref().map(|(id, ..)| *id);\n    if final_edit_set'
assert old.count(a)==1
open(W+F,'w').write(old.replace(a,'    #[cfg(test)]\n    passes::driver::unread(&mut final_judged);\n'+a))
subprocess.run(['bash','$BUILD/631r/t.sh','$BUILD/631r/mut-publishes-again.log','--test','wp530_driver','--','wp631'])
open(W+F,'w').write(new)
