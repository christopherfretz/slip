import subprocess,os,sys,re
mods=sys.argv[1:]
def g(b,l,mod,env): return subprocess.run(['python3','go.py',b,l],env={**os.environ,'PROGS':mod,'V':'1',**env},capture_output=True,text=True).stdout
def parse(t):
    r={}
    for blk in re.split(r'^=== ',t,flags=re.M)[1:]:
        n=blk.split(':')[0]; h,_,rest=blk.partition('   --ord\n'); o,_,l=rest.partition('   --lad\n')
        st=[re.sub(r' (rule|pinned)=.*','',x.strip())[:170] for x in h.split('\n') if 'stop=' in x or 'slip:' in x]
        r[n]=(st,o.split('   stays')[0],l.split('   stays')[0],l)
    return r
for mod in mods:
    a=parse(g(os.getcwd()+'/slip-main','c0',mod,{})); b=parse(g(os.getcwd()+'/slip-mutA','cA',mod,{'M604A':'1'}))
    for n in a:
        m,mu=a[n],b[n]
        print('==',n,'| mutant image == main:',m[2]==mu[2],'| mutant == ordinary:',mu[2]==m[1]); print('   ',*m[0],sep='\n    '); print('    MUT',mu[0][-1])
        if m[2]!=mu[2]: print('  main:\n'+m[2]+'  mutant:\n'+mu[2])
