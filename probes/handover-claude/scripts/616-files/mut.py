import subprocess,sys,re,shutil,os
TREE,TGT=os.environ['TREE'],os.environ['TGT']
W=TREE+'/crates/slip_digest/src/'; L='$BUILD/616-scratch/mut'; os.makedirs(L,exist_ok=True)
M={
'dtor_excluded':('decl.rs','        !member.has(DeclFlags::INVALID)\n','        member.kind() != DeclKind::CXXDestructor && !member.has(DeclFlags::INVALID)\n'),
'deferred_not_written':('decl.rs','                self.write_exc_spec(s, e, !local);\n','                if local && deferred { s.opt(false); } else { self.write_exc_spec(s, e, !local); }\n'),
'member_invalid_guard':('decl.rs','        !member.has(DeclFlags::INVALID)\n            && member.ctx()','        member.ctx()'),
'class_invalid_guard':('decl.rs','                    && !decls.get(class).has(DeclFlags::INVALID)\n',''),
'dependent_guard':('decl.rs','                    && !decls.get(class).has(DeclFlags::DEPENDENT_CTX)\n',''),
'bit_unaccounted':('attrs.rs','    | AttrNode::CHECKED\n    | AttrNode::FROM_SPEC_MATCH;','    | AttrNode::CHECKED;'),
'bit_not_written':('attrs.rs','s.flags(word.bit(flags & AttrNode::FROM_SPEC_MATCH != 0));','s.flags(word);'),
'param_copies_dropped':('attrs.rs','(first && n.flags & AttrNode::FROM_SPEC_MATCH != 0)','(first && false)'),
'param_copies_of_all':('attrs.rs','(first && n.flags & AttrNode::FROM_SPEC_MATCH != 0)','(n.flags & AttrNode::FROM_SPEC_MATCH != 0)'),
'param_all_inherited':('attrs.rs','(first && n.flags & AttrNode::FROM_SPEC_MATCH != 0)','first'),
}
T=[('all',['-p','slip_digest','-p','slip_cli','--lib','--test','differ','--test','equal','--test','verify','--no-fail-fast','--','wp616','wp475','s10_1','differ','equal','local_class','pairs','unresolved_facts'])]
env=dict(os.environ,CARGO_TARGET_DIR=TGT)
for n in sys.argv[1:] or M:
    f,a,b=M[n]; p=W+f; o=open(p).read(); assert o.count(a)==1,(n,o.count(a))
    try:
        open(p,'w').write(o.replace(a,b))
        for t,args in T:
            r=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test',*args],cwd=TREE,env=env,capture_output=True,text=True,errors='replace')
            x=r.stdout+r.stderr; open(f'{L}/{n}.{t}.log','w').write(x)
            fails=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',x,re.M))); res=re.findall(r'test result: .*?(\d+) passed; (\d+) failed',x)
            print(n,t,'rc',r.returncode,res,'KILLED' if fails else ('NOBUILD' if 'could not compile' in x else 'ALIVE'),*fails[:12],flush=True)
    finally: open(p,'w').write(o)
