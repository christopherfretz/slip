import subprocess,os,re
os.chdir('$BUILD/wt/648s2')
IMG='tests/common/image.rs'
A=['-p','slip_apply','--test','image']; X=['-p','xtask','--test','ci','wp240']
M=[
('-O0 kept',IMG,'flag if flag.starts_with("-O") || ','flag if ',A),
('no -O2',IMG,'command.arg("-O2").current_dir','command.current_dir',A),
('-fPIC kept',IMG,'"-fuse-ld=lld" | "-fPIC"','"-fuse-ld=lld"',A),
('a difference is ignored',IMG,'    assert!(known.is_some(), "{gcc} {what}");','    let _ = known;',A),
('programs are not compared',IMG,'if (output.status, &output.stdout) == (clang.status, &clang.stdout) {','if true {',A),
('a stale mark passes',IMG,'assert!(guard.seen.contains(gcc), ','assert!(true || guard.seen.contains(gcc), ',A),
('a missing g++-14 is a skip everywhere',IMG,'assert!(!(required && gcc == REQUIRED), ','assert!(true || !(required && gcc == REQUIRED), ',A),
('the overlay is dropped',IMG,'let tree = self.overlay.as_deref().map(','let tree = self.overlay.as_deref().filter(|_| false).map(',A),
('preflight does not ask for g++-14','xtask/src/ci.rs','if find_on_path("g++-14", path_env.as_deref()).is_none() {','if false {',X),
('skip lines are not grouped','xtask/src/test_runner.rs','*counts.entry(line).or_insert(0) += 1;','counts.insert(line, 1);',X),
]
env=dict(os.environ,CARGO_TARGET_DIR='$BUILD/target/648s2',RUSTFLAGS=os.environ.get('RUSTFLAGS',''))
if not env['RUSTFLAGS']: del env['RUSTFLAGS']
for n,p,a,b,t in [("none",IMG,"","",A),("none",IMG,"","",X)]+[m for m in M if m[0] in ("-O0 kept","no -O2","-fPIC kept") or m[4] is X]:
    s=open(p).read()
    if a: assert s.count(a)==1,(n,s.count(a))
    try:
        if a: open(p,'w').write(s.replace(a,b))
        r=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test','--no-fail-fast']+t[:4]+(['--']+t[4:] if t[4:] else []),env=env,capture_output=True,text=True,stdin=subprocess.DEVNULL)
    finally:
        if a: open(p,'w').write(s)
    f=re.findall(r'^test (\S+).* \.\.\. FAILED',r.stdout,re.M); res=re.findall(r'^test result.*',r.stdout,re.M)
    print(n,'|',f,'|',res[-1:] or r.stderr[-600:],flush=True)
