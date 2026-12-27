import os,re,subprocess,sys
W='$BUILD/wt/574'; log=open(sys.argv[1]).read(); only=sys.argv[2:]
B={}
for m in re.finditer(r'Executable (?:unittests )?(\S+) \((\S+)\)',log):
    n=re.sub(r'-[0-9a-f]+$','',os.path.basename(m[2])); B[n]=m[2]
R=('crates/slip_refactor','relocate_render',['wp232','wp243','wp228','wp574','three_files','mix','inline_ns','macro_copies','over_refusal','empty_root'])
S=('crates/slip_refactor','relocate_survey',['survey_'])
F=('crates/slip_refactor','relocate_refusals',['wp243'])
M=('crates/slip_cli','migrate_run',['wp574'])
U=('crates/slip_cli','slip_cli',['wp574','wp471','rollback'])
X=('xtask','corpus_migrate',['verdict','residue','outcome'])
Y=('xtask','xtask',['no_verdict'])
P=[('ALLKINDS',[R,F,M]),('NOMOVER',[R,S,M]),('NOTIE',[R,S,M]),('LADDER',[M,R]),('REFUSED',[R,S,F]),('BARRIER',[R,M]),('LOCAL',[R,M]),('MEMBERS',[R,M]),('AT',[R]),('HELD',[R,M]),('BASIS',[R]),('NOTE',[S]),('NOTEPROV',[S]),
('NOMINATION',[U]),('PREIMAGE',[U]),('JUDGED',[M]),('LADDERWIN',[M]),('GATE',[M]),('LASTGATE',[M]),('LEDGER',[U]),('HARM',[U]),('NOTHING',[M]),('STDOUT',[M]),
('XVER',[X,Y]),('XVBO',[X,Y]),('XUNCH',[X,Y]),('XALL',[X,Y]),('XTOTAL',[X,Y]),('XJUDGED',[X]),('XRESIDUE',[X]),('XUNIT',[X])]
if not only: P.insert(0,('CLEAN',[R,S,F,M,U,X,Y]))
for mut,ts in P:
    if only and mut not in only: continue
    out=[]
    for d,b,f in ts:
        e=dict(os.environ,SLIP_MUT=mut,CARGO_MANIFEST_DIR=f'{W}/{d}')
        r=subprocess.run([B[b],*f],cwd=f'{W}/{d}',env=e,capture_output=True,text=True,errors='replace')
        k=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',r.stdout,re.M))); t=re.findall(r'test result: \S+ (\d+) passed',r.stdout)
        out.append(f'  {b}: {t[-1] if t else "?"} passed, {len(k)} killed: '+', '.join(k[:14]))
    print(mut,'\n'+'\n'.join(out),flush=True)
print('END',flush=True)
