import subprocess,sys,re,os
R='$BUILD/wt/777t/'; C='crates/slip_verify/src/compare.rs'; N='crates/slip_digest/src/nominee.rs'; S='crates/slip_digest/src/ns_refs.rs'; P='crates/slip_digest/src/spelling.rs'
V=['-p slip_verify --test compare nominee']; D=['-p slip_digest --test spelling --test rules --test map','-p slip_cli --test verify_wrong_images nominees']
M=[
('v-exempt-not-prevented',C,'''    for &o in exemptions.changed() {
        follow(o, Owner::Exempt(o));
    }
    for &o in &exemptions.sites''','''    for &o in &exemptions.sites''',V),
('v-exempt-by-created',C,'''    for &o in exemptions.changed() {
        follow(o, Owner::Exempt(o));
    }
    for &o in &exemptions.sites''','''    for &o in exemptions.changed().iter().chain(exemptions.created()).chain(exemptions.removed()) {
        follow(o, Owner::Exempt(o));
    }
    for &o in &exemptions.sites''',V),
('v-exempt-not-used',C,'Some(&Owner::Exempt(o)) => used.push(o),','Some(&Owner::Exempt(_)) => {}',V),
('v-first-ordinal-only',C,'            of.entry(key).or_insert(as_);\n','            of.entry(key).or_insert(as_);\n            break;\n',V+D[1:]),
('v-site-as-whole',C,'        follow(o, Owner::Site(o));','        follow(o, Owner::Exempt(o));',V),
('v-site-dropped',C,'''        follow(o, Owner::Site(o));''','''        let _ = o;''',V),
('v-site-twice',C,'if !findings.iter().any(|x| x.key == f.key) {','if true {',V),
('v-one-sided-any-side',C,'Some(&Owner::OnlyIn(side)) if side == f.kind => {}','Some(&Owner::OnlyIn(_)) => {}',V+D[1:]),
('v-one-sided-rule-gone',C,'''                (false, true) => follow(key, Owner::OnlyIn(Removed)),
                (true, false) => follow(key, Owner::OnlyIn(Added)),
''','',V),
('v-changed-owner-hides',C,'                _ => {}\n            }\n        },\n    );\n    if of.is_empty()','                (false, false) => follow(key, Owner::OnlyIn(Changed)),\n                _ => {}\n            }\n        },\n    );\n    if of.is_empty()',V+D[1:]),
('d-no-alternate',S,'    let Some(target) = w.ast.using_target(d) else { return };\n    let ns = w.entity(w.ast.resolve_alias(target));\n    let keys = w.ns_view_keys(ns);\n    if keys.len() < 2 {','    let Some(target) = w.ast.using_target(d) else { return };\n    let ns = w.entity(w.ast.resolve_alias(target));\n    let keys = w.ns_view_keys(ns);\n    if keys.len() < 200 {',D),
('d-alternate-of-read-only',S,'''        || w.read_only_by_path(d)
        || !w.owned(d)
    {
        return;
    }
    let Some(target) = w.ast.using_target(d) else { return };
    let ns = w.entity(w.ast.resolve_alias(target));''','''    {
        return;
    }
    let Some(target) = w.ast.using_target(d) else { return };
    let ns = w.entity(w.ast.resolve_alias(target));''',D),
('d-instance-without-holder',N,'if text_is_held(w, from) { Form::Instance }','if text_is_held(w, from) || true { Form::Instance }',D),
('d-instance-without-meets',N,'return holds_text(w, e) && meets(w, x, e);','return holds_text(w, e);',D),
('d-instance-in-place',N,'if text_is_held(w, from) { Form::Instance }','if text_is_held(w, from) && false { Form::Instance }',D),
('d-ordinal-not-written',N,'s.uv(MARK_OWN).uv(k as u64);','s.uv(MARK_OWN).uv(k as u64 & 0);',D),
('d-operand-without-unit',N,'Form::Derived if has_unit(w, d) => Form::Instance,','Form::Derived => Form::Instance,\n        #[allow(unreachable_patterns)]',D),
('d-derived-in-place',N,'    } else if !declared {\n        Form::Derived\n','    } else if !declared {\n        Form::InPlace\n',D+['-p slip_cli --test migrate_run nominees']),
('d-undecided-owner-has-none',N,'    if owner.cause().is_some() {\n        decls.extend(met);\n    }\n','    let _ = met;\n',D),
('d-unmet-has-none',N,'if !own.contains(d) && !met.contains(d) {','if false {',D),
('s-any-key',S,'            && keys.iter().any(|(_, k)| k == want)\n','',D[:1]),
('s-namespace-scope-too',S,'        ) || self.directive_scope(d).is_some()\n','        )\n',D[:1]),
('s-key-with-a-cause',S,'            && !self.ns_by_key().key_causes.contains_key(want)\n    }','    }',D[:1]),
('s-either-key-gone',P,'if self.keys.ns_block_nominee_has(d, &want) && !self.walk().collides(&want) {','if false && self.keys.ns_block_nominee_has(d, &want) {',D[:1]),
('s-collision',P,'if self.keys.ns_block_nominee_has(d, &want) && !self.walk().collides(&want) {','if self.keys.ns_block_nominee_has(d, &want) {',D[:1]),
]
only=sys.argv[1:]
for name,f,a,b,tests in M:
    if only and name not in only: continue
    t=open(R+f).read()
    if t.count(a)!=1: print(name,'PATTERN',t.count(a),flush=True); continue
    open(R+f,'w').write(t.replace(a,b))
    try:
        out=[]; built=True
        for x in tests:
            pk,_,flt=x.partition(' nominee'); flt=('nominee'+flt) if _ else ''; flt+=' wp611_a_directive' if 'wrong_images' in x else ''
            E='. $ENV_FILE; CARGO_TARGET_DIR=$BUILD/target/777t bash $BUILD/heavy.sh '
            if 'slip_cli' in x: r=subprocess.run(E+f'cargo test {pk} --no-fail-fast -- --test-threads 4 {flt}',shell=True,cwd=R,capture_output=True,text=True)
            else: # tests of a second or so: built in a compile slot, run at once
                r=subprocess.run(E+f'cargo test {pk} --no-run',shell=True,cwd=R,capture_output=True,text=True)
                for bn in re.findall(r'Executable \S+ \((\S+)\)',r.stderr) if r.returncode==0 else []:
                    q=subprocess.run(f'. $ENV_FILE; timeout 600 {bn} --test-threads 4 {flt}',shell=True,cwd=R+'crates/'+pk.split()[1],capture_output=True,text=True); r.stdout+=q.stdout; r.stderr+=q.stderr
                    if q.returncode and not re.search(r'FAILED',q.stdout): r.stdout+='\nerror: run '+bn
            o=r.stdout+r.stderr
            if re.search(r'^error(\[|: (?!test failed|\d+ target))',o,re.M): built=False; out.append(re.search(r'^error.*',o,re.M).group(0)); break
            out+=re.findall(r'^test (\S+) \.\.\. FAILED',o,re.M)
            if out: break
        print(name,'NOT BUILT' if not built else 'killed' if out else 'SURVIVED',' '.join(out[:8]),flush=True)
    finally: open(R+f,'w').write(t)
print('DONE')
