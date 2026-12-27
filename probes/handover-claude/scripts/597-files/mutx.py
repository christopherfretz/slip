# One build with every mutant behind an environment switch; then each binary once per mutant.
import subprocess,sys,os,re,concurrent.futures as cf
R0='$BUILD/wt/597/crates/slip_script/src/'
Q=R0+'kiln_subject/queries.rs';R=R0+'kiln_subject/references.rs';C=R0+'kiln_subject/calls.rs';E=R0+'effects.rs';H=R0+'host.rs'
z=lambda n:'crate::zz("%s")'%n
M=[
('type-not-canonical',Q,'        let c = types.canonical(q);\n','        let c = if Z { q } else { types.canonical(q) };\n'),
('type-placeholder-pointer',Q,'                TypeView::Pointer(t)\n','                TypeView::Pointer(_) if Z => return Some(Type(c.to_raw())),\n                TypeView::Pointer(t)\n'),
('type-placeholder-return',Q,'                TypeView::Function(f) => f.ret(),\n','                TypeView::Function(_) if Z => return Some(Type(c.to_raw())),\n                TypeView::Function(f) => f.ret(),\n'),
('entity-of-enum',Q,'        let e = self.entity(d);\n        self.is_entity(e).then','        if Z && self.kind(d) == DeclKind::Enum { return None; }\n        let e = self.entity(d);\n        self.is_entity(e).then'),
('param-as-declared',Q,'                let i = self.parameters_of(f)','                if Z { return Ok(ast.decls.get(d).ty().and_then(|q| self.known_type(q))); }\n                let i = self.parameters_of(f)'),
('param-of-no-function',Q,'                    .filter(|&f| function_kind(self.kind(f)))\n','                    .filter(|&f| function_kind(self.kind(f)) || Z)\n'),
('ctor-has-type',Q,'            DeclKind::CXXConstructor | DeclKind::CXXDestructor => Err','            DeclKind::CXXConstructor | DeclKind::CXXDestructor if !Z => Err'),
('partial-has-type',Q,'DeclKind::Var if ast.partial_spec_info(d).is_some()','DeclKind::Var if !Z && ast.partial_spec_info(d).is_some()'),
('array-first-declaration',Q,'            if bound {\n','            if bound || Z {\n'),
('override-not-origin',Q,'                        if origin != from {','                        if origin != from && !Z {'),
('override-unsorted',Q,'                        v.sort_by(|&a, &b| self.entity_order(a, b));\n','                        if !Z { v.sort_by(|&a, &b| self.entity_order(a, b)); } else { v.sort_unstable_by(|a, b| b.cmp(a)); }\n'),
('override-swapped',Q,'let map = if up {','let map = if up != Z {'),
('override-any-kind',Q,'        if !self.decl(e.0).is_some_and(|d| function_kind(self.kind(d))) {','        if !Z && !self.decl(e.0).is_some_and(|d| function_kind(self.kind(d))) {'),
('override-each-redeclaration',Q,'|| self.entity(m) != m {','|| (!Z && self.entity(m) != m) {'),
('effects-inner-node',C,'        self.call_index().outer.get(&x.0).copied().or_else(','        if Z { return self.expr(x.0); }\n        self.call_index().outer.get(&x.0).copied().or_else('),
('effects-argument-not-wrapped',C,'                                if written != a {\n','                                if written != a && !Z {\n'),
('effects-call-not-wrapped',C,'                                ) {\n                                    outer.entry','                                ) && !Z {\n                                    outer.entry'),
('effects-negated',Q,'self.outermost(x).is_none_or(|e| side_effects::has_side_effects(self.ast, e))','self.outermost(x).is_none_or(|e| side_effects::has_side_effects(self.ast, e) != Z)'),
]+[('role-'+r,R,None,'        Role::%s if Z => None,\n'%r) for r in ['UsingDecl','UsingDirective','NamespaceAlias','Elaborated','SpecTarget','Concept','Designator','Redecl']]+[
('chain-is-use',R,'declarative.holds(&r).then_some','(!Z && declarative.holds(&r)).then_some'),
('using-one-of-set',R,'                            if !referents.contains(&e) {','                            if !Z && !referents.contains(&e) {'),
('using-enum-as-using',R,'                    if unit.ast().decls.get(u).kind() == DeclKind::UsingEnum {','                    if !Z && unit.ast().decls.get(u).kind() == DeclKind::UsingEnum {'),
('own-name-kept',R,'if r.role == Role::Redecl && x.origin == referent {','if !Z && r.role == Role::Redecl && x.origin == referent {'),
('joined-with-use',R,'declarative: context.is_some(),','declarative: context.is_some() && !Z,'),
('callee-declarative',R,'if context.is_none() {','if context.is_none() || Z {'),
('never-declarative',R,'self.reference(r).and_then(|x| x.context)','self.reference(r).and_then(|x| x.context).filter(|_| !Z)'),
('name-range-any-extent',E,'            if !subject.is_declarative(x) {\n','            if !Z && !subject.is_declarative(x) {\n'),
('name-range-no-own-name',E,'        let refs = self.references_named(r)?;\n        let decls','        if Z && !whole.is_empty() { return Ok(None); }\n        let refs = self.references_named(r)?;\n        let decls'),
('name-range-without-declaration',E,'(refs.is_empty() || !whole.is_empty())','(refs.is_empty() || (!Z && !whole.is_empty()))'),
('own-name-parent-of-specialisation',E,'if !referred.contains(&subject.origin(declared))','if Z || !referred.contains(&subject.origin(declared))'),
('references-at-unchecked',E,'            self.subject_value("references_at", Value::Reference(x))?;\n            if','            if !Z { self.subject_value("references_at", Value::Reference(x))?; }\n            if'),
('expect-changed-type',E,'        if let Value::Type(_) = v {\n            return Err(self.wrong_kind(v, "a reference or an exp','        if let Value::Type(_) = v && !Z {\n            return Err(self.wrong_kind(v, "a reference or an exp'),
('message-no-way-out',E,'        let Value::Reference(r) = v else { return String::new() };\n','        let Value::Reference(r) = v else { return String::new() };\n        if Z { return String::new(); }\n'),
('type-entity-refused',H,'                Value::Type(t) => Answer::Info(s','                Value::Type(t) if !Z => Answer::Info(s'),
]
ONLY='''array-first-declaration effects-call-not-wrapped role-UsingDecl role-NamespaceAlias role-Redecl joined-with-use callee-declarative never-declarative name-range-any-extent name-range-no-own-name name-range-without-declaration own-name-parent-of-specialisation references-at-unchecked expect-changed-type message-no-way-out type-entity-refused'''.split()
os.chdir('$BUILD/wt/597'); O='$BUILD/target/597/'
orig={f:open(f).read() for f in {Q,R,C,E,H,R0+'lib.rs'}}
new=dict(orig)
roles=''.join(b.replace('Z',z(n),1) for n,f,a,b in M if a is None)
bad=0
for n,f,a,b in M:
    if a is None: continue
    if new[f].count(a)!=1: print(n,new[f].count(a)); bad=1; continue
    new[f]=new[f].replace(a,re.sub(r'\bZ\b',z(n),b))
a='    match role {\n'
if new[R].count(a)!=1: print('roles'); bad=1
new[R]=new[R].replace(a,a+roles)
new[R0+'lib.rs']+='\npub(crate) fn zz(n: &str) -> bool {\n    static M: std::sync::OnceLock<String> = std::sync::OnceLock::new();\n    M.get_or_init(|| std::env::var("ZZ_MUT").unwrap_or_default()) == n\n}\n'
assert set(ONLY)<={n for n,*_ in M}
print(len(M),'mutants, bad',bad)
if bad or sys.argv[1:]==['check']: sys.exit(bad)
env=dict(os.environ,CARGO_TARGET_DIR='$BUILD/target/597',RUST_TEST_THREADS='6')
try:
    for f in new: open(f,'w').write(new[f])
    T=['api','wire','effects','subject_entities','subject_references','subject_keys','header']
    r=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test','--no-run','-p','slip_script']+sum((['--test',t] for t in T),[]),env=env,capture_output=True,text=True)
    r2=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test','--no-run','-p','slip_cli','--test','identifier_obligation'],env=env,capture_output=True,text=True)
finally:
    for f in orig: open(f,'w').write(orig[f])
if r.returncode or r2.returncode: print('BUILD'); print((r.stderr+r2.stderr)[-6000:]); sys.exit(1)
ORDER=['wire','effects','header','subject_entities','subject_keys','api','subject_references','identifier_obligation']
bins=sorted(re.findall(r'Executable tests/(\w+)\.rs \((\S+)\)',r.stderr+r2.stderr),key=lambda b:ORDER.index(b[0]))
print(len(bins),'binaries')
def one(m):
    fails=[]
    for name,b in bins:
        if fails and name in ('subject_references','identifier_obligation'): break
        d='$BUILD/wt/597/crates/'+('slip_cli' if name=='identifier_obligation' else 'slip_script')
        p=subprocess.run([b if b[0]=='/' else '$BUILD/wt/597/'+b],cwd=d,env=dict(env,ZZ_MUT=m),capture_output=True,text=True,timeout=900)
        t=p.stdout+p.stderr
        fails+=[name+':'+x.rstrip(':') for x in re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M)+re.findall(r'^FAIL (\S+)',t,re.M)]
        if p.returncode and not fails: fails.append(name+':rc%d'%p.returncode)
    return sorted(set(fails))
out=open(O+'mutx2.txt','w')
for m in ['(none)']+ONLY:
    k=one(m); print(m,'KILLED' if k else 'SURVIVED',len(k),k[:5],file=out,flush=True)
print('done')
