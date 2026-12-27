import subprocess,re,shutil,os
R='$BUILD/wt/617u/crates/'; O=R+'slip_verify/src/outcome.rs'; N=R+'slip_verify/src/run.rs'; C=R+'slip_verify/src/compare.rs'
M=[('a1 not_written says no',O,'    cause.starts_with("unsupported ")\n','    cause.starts_with("nothing ")\n'),
('a3 waived ignored in holds',N,'                not_written && !self.waived\n','                not_written\n'),
('a3b waived count kept',N,'            definite.not_written = 0;\n',''),
('a4 count without the arm',N,'            + definite.recorded\n            + definite.not_written;','            + definite.recorded;'),
('a5 first cause',O,'    all.min_by_key(rank)\n','    let _ = rank;\n    let mut all = all;\n    all.next()\n'),
('a6 post image only',O,'let all = post.into_iter().chain(pre).flat_map','let all = post.or(pre).into_iter().flat_map'),
('a7 annotations never lack',O,'!(is_annotation(cause) && f.pre.is_some() && f.post.is_some())','!is_annotation(cause)'),
('a8 annotations always lack',O,'not_written(cause) && !(is_annotation(cause) && f.pre.is_some() && f.post.is_some())','not_written(cause)'),
('a9 listed ignores the cause',N,'let lacks = self.not_written > 0\n                    && cause.is_some_and(|c| crate::outcome::lacks_a_part(f, c));','let _ = cause;\n                let lacks = self.not_written > 0;'),
('c3 differing not counted',O,'        differ += u64::from(before != after);\n','        differ += u64::from(before != after) * 0;\n'),
('c4 pair of complete units',C,'if a != b => Some([pre, post])','if a || b || a == b => Some([pre, post])')]
env=dict(os.environ,CARGO_TARGET_DIR='$BUILD/target/617u')
for n,f,a,b in M:
    t=open(f).read(); assert t.count(a)==1,(n,t.count(a))
    open(f,'w').write(t.replace(a,b))
    try:
        q=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test','--no-run','-p','slip_verify'],cwd='$BUILD/wt/617u',capture_output=True,text=True,env=env); o=q.stdout+q.stderr
        if q.returncode: print(n,'NO BUILD',[l for l in o.splitlines() if l.startswith('error')][:3],flush=True); continue
        bad=[]
        for b_ in re.findall(r'\(($BUILD/target/617u/debug/deps/[^)]*)\)',o):
            r=subprocess.run(['nice','-n','10',b_,'--test-threads','2'],cwd='$BUILD/wt/617u/crates/slip_verify',capture_output=True,text=True)
            bad+=re.findall(r'^test (\S+) \.\.\. FAILED',r.stdout,re.M)
        print(n,'KILLED '+' '.join(sorted(set(bad))[:6]) if bad else 'SURVIVES',flush=True)
    finally: open(f,'w').write(t)
print('END')
