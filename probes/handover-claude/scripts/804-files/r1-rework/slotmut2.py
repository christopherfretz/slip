import subprocess,sys,re,os
R='$BUILD/wt/713/'; S='crates/slip_cli/src/emitted/slots.rs'; C='crates/slip_cli/src/emitted/compare.rs'; J='crates/slip_cli/src/emitted/judge.rs'
M=[
('overlap',S,'Some((start, end)) if from < end =>','Some((start, end)) if from < end && from > to =>'),
('apart',S,'(apart && !self.unread).then_some(out)','(!self.unread && (apart || true)).then_some(out)'),
('unread',S,'(apart && !self.unread).then_some(out)','(apart && (!self.unread || true)).then_some(out)'),
('before',S,'*before.entry(b).or_insert(a) != a','{ before.entry(b).or_insert(a); false }'),
('here',S,'*here.entry(a.0).or_insert(b.0) != b.0','{ here.entry(a.0).or_insert(b.0); false }'),
('there',S,'*there.entry(b.0).or_insert(a.0) != a.0','{ there.entry(b.0).or_insert(a.0); false }'),
('own',S,'own.contains(&(a.0, b.1))','(own.contains(&(a.0, b.1)) || true)'),
('raw0',S,' && !raw(0, a.0)',''),
('raw1',S,' && !raw(1, b.0)',''),
('part-size',S,'a.at - from);','0);'),
('cold',S,'symbol.split_once(".cold").map_or(symbol, |(whole, _)| whole)','symbol'),
('due',S,'is_some_and(|due| due != self.depth)','is_some_and(|due| due != self.depth && false)'),
('push',S,'self.due = Some(self.depth + 8);','self.due = None;'),
('depth',S,'at: number - self.depth,','at: number,'),
('part',S,'if of_a.iter().map(|m| m.1).eq(of_b.iter().map(|m| m.1)) {','if of_a.len() == of_b.len() {'),
('version',S,'KNOWN.contains(&minor) && patch(last)','patch(last)'),
('clang',S,'Some((_, version)) => ("clang", version','Some((_, version)) => ("g++", version'),
('why',S,'why.extend(["; ", &unread]);','let _ = (&why, &unread);'),
('other-text',S,'named(plain, verbose).ok_or(OTHER_TEXT)?;','if let Some(l) = named(plain, verbose) { l } else { return Ok(None) };'),
('failed',J,'side.map_err(failed)?','side.map_err(|e: String| failed(e).split(\':\').next().unwrap_or_default().to_owned())?'),
('empty',S,'    if marks.is_empty() {\n        return Ok(None);\n    }\n',''),
('minus',S,"c.is_ascii_digit() || c == '-'","c.is_ascii_digit()"),
('text',S,'            _ => return None,\n        }\n    }\n    lines.next()','            _ => {}\n        }\n    }\n    lines.next()'),
('rest',S,'lines.next().is_none().then_some(out)','Some(out)'),
('elsewhere',S,"if elsewhere && line.contains('(')",'if elsewhere && false'),
('widest',S,'a.width.unwrap_or(WIDEST)','a.width.unwrap_or(1)'),
('spilled-width',S,'spilled.push((a.at, a.at + a.width?));','spilled.push((a.at, a.at + a.width.unwrap_or(8)));'),
('cfi',S,'_ if name.starts_with(".cfi_") => return None,\n',''),
('restore',S,'self.depth = self.kept.pop()?','{ self.kept.pop()?; }'),
('app',S,"let read = if text.starts_with('#') {","let read = if text.starts_with(\"##\") {"),
('names-first',C,'    names.extend(slots::mixed(&slots));\n',''),
('verdict',C,'    if let Some(entity) = slots::mixed(&slots).first() {','    if let Some(entity) = slots::mixed(&slots).first().filter(|_| false) {'),
('plain',C,'lines.map(|line| slots::plain(line)).collect()','lines.cloned().collect()'),
('masked',S,'        || compare::compare(&masked(source), &masked(image), moved, demangle)?.verdict\n            == found.verdict\n',''),
]
def run():
    b=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test','-p','slip_cli','--lib','--no-run'],cwd=R,env=dict(os.environ),capture_output=True,text=True)
    m=re.search(r'\(($BUILD/target/713/debug/deps/slip_cli-\S+)\)',b.stderr)
    if b.returncode or not m: return b
    return subprocess.run(['nice','-n','10',m.group(1),'emitted::','--test-threads','6','--skip','wp713_one_change_is_seen_in'],cwd=R+'crates/slip_cli',capture_output=True,text=True)
if subprocess.run(['git','-C',R,'status','--porcelain','-uno'],capture_output=True).stdout.strip(): sys.exit('dirty')
want=sys.argv[1:]
env=dict(os.environ)
r=run(); print('base',re.findall('test result.*',r.stdout+r.stderr),(r.stdout+r.stderr)[-300:] if r.returncode else '',flush=True)
for name,f,a,b in M:
    if want and name not in want: continue
    p=R+f; s=open(p).read()
    if s.count(a)!=1: print(name,'NOT APPLICABLE',s.count(a),flush=True); continue
    open(p,'w').write(s.replace(a,b))
    try:
        r=run()
    finally: open(p,'w').write(s)
    t=r.stdout+r.stderr
    f_=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M)))
    e=re.findall(r'^error.*',t,re.M)
    print(name,'KILLED' if f_ else ('BUILD '+(e[0] if e else '?') if not re.search('test result',t) else 'SURVIVED'),[x.split('::')[-1] for x in f_][:4],flush=True)
print('MUTDONE')
