import subprocess, sys, os, json
W='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-188'
LOG='/Volumes/AgentWork/slip-helper/.build/review-188/mut.log'
RS='crates/slip_digest/src/relax_str.rs'
RX='crates/slip_digest/src/relax.rs'
SP='crates/slip_digest/src/spelling.rs'
CMP='crates/slip_verify/src/compare.rs'
RUN='crates/slip_verify/src/run.rs'
GU='crates/slip_verify/src/guards.rs'
VJ='crates/slip_cli/src/verify_job.rs'
OV='crates/slip_model/src/formats/overlay.rs'
GSTR=('slip_cli','--test','gstr')
M=[
 ('A3',[(RX,'e.uv(1).bytes(p);','e.uv(0).bytes(p);')],[('slip_digest','--test','relaxed')]),
 ('B2',[(CMP,'try_step_2r(key, pk, qk, (&r, &a), alt_keys, cx, exemptions, relaxed_stats)?','try_step_2r(key, pk, qk, (&r, &a), &[], cx, exemptions, relaxed_stats)?')],[('slip_verify','--test','relaxed')]),
 ('B6',[(VJ,'    if relaxed_active_for(declared, sites_enabled) {\n        base.written = true;','    if true {\n        base.written = true;')],[('slip_cli','--test','verify_job','wp187')]),
 ('B7',[(VJ,'    let relax_on = relaxed_active_for(&params.declared, sites_on);\n    let mut base = ParseOptions::default();\n    base.lookups = true;','    let relax_on = true;\n    let mut base = ParseOptions::default();\n    base.lookups = true;')],[('slip_cli','--test','verify_job','wp187')]),
 ('G1',[(RS,'    if !can_decay {\n        return SiteDecision::NotAdmitted;\n    }','')],[GSTR]),
 ('G2',[(RS,'    if ast.exprs.end_loc(expr).is_some_and(|end| end != loc) {','    if false && ast.exprs.end_loc(expr).is_some_and(|end| end != loc) {')],[GSTR]),
 ('G3',[(RS,'    if ast.exprs.end_loc(expr).is_some_and(|end| end != loc) {','    if false && ast.exprs.end_loc(expr).is_some_and(|end| end != loc) {'),(RS,'    if decoded_bytes.as_slice() != lit_bytes {','    if false {')],[GSTR]),
 ('G4',[(RS,'        } else {\n            return SiteDecision::NotAdmitted;\n        }\n    }\n    if cursor != lit_bytes.len() {\n        return SiteDecision::NotAdmitted;\n    }','        } else {\n            sep_before.push(true);\n        }\n    }')],[GSTR]),
 ('G5',[(RS,'                        // Partly covered token: fail closed (strict).\n                        return SiteDecision::NotAdmitted;','                        edited_by = Some(m_idx);')],[GSTR]),
 ('G6',[(RS,'            if u64::from(aligned[start].tok_lo) != edit_lo\n                || u64::from(aligned[i - 1].tok_hi) != edit_hi\n            {','            if false {')],[GSTR]),
 ('G7',[(RS,'parts.push(MarkedPart::Marked(m.payload()));','parts.push(MarkedPart::Marked(Vec::new()));')],[GSTR]),
 ('G8',[(CMP,'if pre_s.marks.is_empty() || pre_s.marks != post_s.marks {','if pre_s.marks.is_empty() {')],[('slip_verify','--test','relaxed'),GSTR]),
 ('G9',[(VJ,'|id: u64| post_held.contains(&id) && pre_held.contains(&id);','|id: u64| post_held.contains(&id);')],[GSTR]),
 ('G10',[(VJ,'|id: u64| post_held.contains(&id) && pre_held.contains(&id);','|_id: u64| true;')],[GSTR]),
 ('G11',[(RS,'if span.pre_lo >= span.pre_hi || span.post_lo >= span.post_hi {','if span.post_lo >= span.post_hi {')],[GSTR]),
 ('G12',[(SP,'if p != &m.file || *lo != pre_lo || *hi != pre_hi {','if p != &m.file || *lo < pre_lo || *hi > pre_hi {')],[GSTR]),
 ('G13',[(VJ,'if !check_overlay_spans(&pre_bytes, post_bytes, &file.spans) {','if false {')],[GSTR]),
 ('G14',[(RS,'parts.push(MarkedPart::Unmarked(bytes));','parts.push(MarkedPart::Unmarked(Vec::new()));')],[GSTR]),
 ('G15',[(RUN,'if any_strings && !self.relaxed_fold.overlay_has_spans {','if false {')],[('slip_verify','--test','relaxed')]),
 ('R1',[(SP,'            saw_any = true;\n            let origin = written::origin(unit, *referent);\n            if check.key(origin) != Some(m.key) {\n                all_match = false;\n                break;\n            }','            let origin = written::origin(unit, *referent);\n            if check.key(origin) == Some(m.key) {\n                saw_any = true;\n            }')],[GSTR]),
 ('R2',[(SP,'            continue;\n        }\n        let mut saw_any = false;','        }\n        let mut saw_any = false;')],[GSTR]),
 ('R3',[(RS,'            if count == 1\n','            if count >= 1\n')],[GSTR]),
 ('R4',[(GU,'    pre[pre_cur..] == post[post_cur..]\n}','    true\n}')],[('slip_verify','--lib','guards'),GSTR]),
 ('R5',[(OV,'                if !pre_ok || !post_ok {','                if false {')],[('slip_model','--test','editset'),('slip_model','--test','editset_properties')]),
 ('R6',[(OV,'        let spans = if version >= 2 {','        let spans = if version >= 3 {')],[('slip_model','--test','editset')]),
 ('R7',[(RS,'        if !sm.is_written_in_scratch_space(sp_loc) && sm.load_report(file).is_clean() {','        if true {')],[GSTR]),
 ('R8',[(VJ,'|id: u64| post_held.contains(&id) && pre_held.contains(&id);','|id: u64| pre_held.contains(&id);')],[GSTR]),
]
only=set(sys.argv[1:])
def log(s):
    with open(LOG,'a') as f: f.write(s+'\n')
env=os.environ.copy()
for name,subs,tests in M:
    if only and name not in only: continue
    files=set()
    ok=True
    for (p,old,new) in subs:
        fp=os.path.join(W,p); s=open(fp).read()
        c=s.count(old)
        if c!=1:
            log(f'{name}: PATTERN COUNT {c} in {p}'); ok=False; break
        open(fp,'w').write(s.replace(old,new)); files.add(p)
    if ok:
        res=[]
        for t in tests:
            cmd=['cargo','test','-p',t[0]]+list(t[1:3])
            if len(t)>3: cmd += [t[3]]
            r=subprocess.run(['bash','-c','source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1; export SLIP_TEST_ROOT=/build/slip-helper/zz-188; '+' '.join(cmd)+' 2>&1'],cwd=W,capture_output=True,text=True,timeout=1500)
            out=r.stdout
            if 'could not compile' in out or 'error[E' in out:
                res.append((' '.join(t),'COMPILE-ERROR'))
                log(out[-3000:])
                break
            failed=[l.split()[1] for l in out.splitlines() if l.startswith('test ') and l.endswith('FAILED')]
            summ=[l for l in out.splitlines() if l.startswith('test result')]
            res.append((' '.join(t), 'KILLED' if r.returncode!=0 else 'survived', failed[:8], summ[-1:] ))
            if r.returncode!=0: break
        log(f'{name}: {res}')
    for p in files:
        subprocess.run(['git','checkout','--',p],cwd=W)
log('DONE '+' '.join(sorted(only)) if only else 'DONE ALL')
