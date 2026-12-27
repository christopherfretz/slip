import subprocess,shutil,re,time
W='$BUILD/wt/472f/'; SU='crates/slip_cli/src/migrate_run/start_up.rs'; VC='crates/slip_cli/src/verify_cmd.rs'
keep={f:open(W+f).read() for f in (SU,VC)}
for f in keep: open('$BUILD/631r/keep/'+f.split('/')[-1],'w').write(keep[f])
L='&mut inputs.iter().map(|f| f.path.as_slice())'
C='matches!(s, State::Verified | State::Mismatch)'
M=[('only-main',SU,L,'&mut std::iter::once(observer.main.path.as_slice())'),
('nothing-loaded',SU,L,'&mut std::iter::empty::<&[u8]>()'),
('kept-answer-without-inputs',SU,'return Ok((kept, inputs));','return Ok((kept, Vec::new()));'),
('fresh-answer-without-inputs',SU,'    Ok((answer, inputs))','    Ok((answer, Vec::new()))'),
('note-always',VC,C,'{ let _ = s; true }'),
('note-any-state',VC,C,'!matches!(s, State::Failed)'),
('note-verified-only',VC,C,'matches!(s, State::Verified)'),
('note-mismatch-only',VC,C,'matches!(s, State::Mismatch)'),
('note-never',VC,'writeln!(out, "{START_UP_ORDER}")','writeln!(err, "{START_UP_ORDER}")')]
import sys
for n,f,a,b in [m for m in M if m[1]==SU]:

    s=keep[f]; assert s.count(a)==1,(n,s.count(a))
    open(W+f,'w').write(s.replace(a,b))
    log=f'$BUILD/631r/mut-{n}.log'
    if f==SU and n.startswith(('kept','fresh')): args=['--lib','--test','migrate_run','--no-fail-fast','--','start_up']
    else: args=['--test','migrate_run','--no-fail-fast','--','wp631','--test-threads','4']
    subprocess.run(['bash','$BUILD/631r/t.sh',log]+args)
    t=open(log).read(); open(W+f,'w').write(s)
    print(time.strftime('%T'),n,'COMPILE ERROR' if 'could not compile' in t else re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M) or 'SURVIVES',flush=True)
