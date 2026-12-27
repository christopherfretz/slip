import subprocess,sys,re,os,json
R='$BUILD/wt/713r/'; S='crates/slip_cli/src/emitted/slots.rs'; J='crates/slip_cli/src/emitted/judge.rs'; X='crates/slip_cli/src/migrate_run/second.rs'
F3=[('W1',S,'return Some(8);\n    }\n    let vector','return Some(1);\n    }\n    let vector'),
('W2',S,'            64\n','            16\n'),('W3',S,'            32\n','            16\n'),
('W6',S,'"movd" | "movslq" => return Some(4)','"movd" | "movslq" => return Some(1)'),
('W8',S,'"movswq" => return Some(2)','"movswq" => return Some(1)'),
('W9',S,'of_scalar("sd") => return Some(8)','of_scalar("sd") => return Some(4)'),
('W10',S,'of_scalar("ss") => return Some(4)','of_scalar("ss") => return Some(1)'),
('W11',S,"[('b', 1), ('w', 2), ('l', 4), ('q', 8)]","[('b', 1), ('w', 1), ('l', 1), ('q', 1)]"),
('W12',S,'INTEGER.contains(&at).then_some(bytes)','(INTEGER.contains(&at) || true).then_some(bytes)'),
('W12b',S,'INTEGER.contains(&at).then_some(bytes)','Some(if INTEGER.contains(&at) { bytes } else { 1 })'),
('N1',S,"names.is_empty() || names.starts_with('#')","names.is_empty() || !names.starts_with(\"#!\")"),
('F5',S,'names.len() == of.len() && names[operand] == SPILLED','names.get(operand) == Some(&SPILLED)'),
('S6',S,'("movq", ["%rsp", _], 1) => return Some(Use::Copied)','("movq", ["%rsp", _], 1) => return Some(Use::None)'),
('F12',S,'Use::Copied => Some(access(0, 0, Some(1), false))','Use::Copied => Some(access(0, 0, Some(0), false))'),
('L3',S,'Some((start, end.max(to)))','Some((start, to))'),
('A7',S,'own.contains(&(a.0, b.1))','own.iter().any(|o| o.1 == b.1)'),
('id',S,'{OPEN}{id},{from}','{OPEN}{},{from}'.replace('{}','0'))]
F5=[('S1',S,'[&str; 3] = ["%rsp", "%esp", "%sp"]','[&str; 2] = ["%rsp", "%sp"]'),('S1b',S,'[&str; 3] = ["%rsp", "%esp", "%sp"]','[&str; 2] = ["%rsp", "%esp"]'),
('S4',S,'if line == "leave" || line.contains','if line.contains'),
('F6',S,'POINTER.iter().any(|name| text.contains(name)) {','false {')]
F4=[('J4',J,'side.as_ref().map_or(true, |side| side.seconds > 0.0)','side.as_ref().map_or(true, |_| true)'),
('J4b',J,'again.compiles += u64::from(side.as_ref()','again.compiles = u64::from(side.as_ref()'),
('J6',J,'again.cpu += side.as_ref()','again.cpu = side.as_ref()')]
F4+=[('Q3',X,'("cpu_seconds", Value::Float(cpu))','("cpu_seconds", Value::Float(0.0 * cpu))'),
('Q3b',X,'("cpu_seconds", Value::Float(cpu))','("cpu_seconds", Value::Float(cpu.min(0.0)))'),
('Q4',X,'(n > 0).then_some(line)','Some(line)')]
def run(kind,flt):
    b=subprocess.run(['bash','$BUILD/heavy-first.sh','cargo','test','-p','slip_cli',*kind,'--no-run'],cwd=R,capture_output=True,text=True)
    m=re.findall(r'\(($BUILD/target/713r/debug/deps/\S+)\)',b.stderr)
    if b.returncode or not m: return b
    e={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}
    return subprocess.run(['nice','-n','10',m[-1],*flt,'--test-threads','6'],cwd=R+'crates/slip_cli',capture_output=True,text=True,env=e)
P=[('plain','crates/slip_cli/src/emitted/compare.rs','lines.map(|line| slots::plain(line)).collect()','lines.cloned().collect()')]
which,kind,flt=sys.argv[1],sys.argv[2].split(),sys.argv[3:]
for name,f,a,b in globals()[which]:
    p=R+f; s=open(p).read()
    if s.count(a)!=1: print(name,'NOT APPLICABLE',s.count(a),flush=True); continue
    open(p,'w').write(s.replace(a,b))
    try: r=run(kind,flt)
    finally: open(p,'w').write(s)
    t=r.stdout+r.stderr; k=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M))); e=re.findall(r'^error.*',t,re.M)
    print(name,'KILLED' if k else ('BUILD '+(e[0] if e else '?') if 'test result' not in t else 'SURVIVED'),[x.split('::')[-1] for x in k],flush=True)
print('MUTDONE')
