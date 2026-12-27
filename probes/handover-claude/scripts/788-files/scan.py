# one TU: the front end's own dump -> per definition with a paste chain that follows `::` in the replacement list
import sys,json,subprocess,shlex,re,os,hashlib
K='$BUILD/target/kilnpp/release/kiln'; OUT='$BUILD/788-scratch/scan'
def one(e):
    f=e['file']; o=OUT+'/'+hashlib.sha1((f+e.get('output','')).encode()).hexdigest()[:16]+'.json'
    if os.path.exists(o): return 0
    a=shlex.split(e['command'])[1:]; b=[]; i=0
    while i<len(a):
        if a[i]=='-o': i+=2; continue
        if a[i]!='-c' and not a[i].startswith('-W'): b.append(a[i])
        i+=1
    p=subprocess.Popen([K,'-fsyntax-only','-w','-fkiln-dump-pp-record']+b,cwd=e['directory'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors='replace')
    D={};done=False;err=0
    for l in p.stdout:
        if l.startswith('def '):
            m=re.match(r'def (\S+) (\S+?)(\(.*?\))? file dir \S+ = (.*)$',l)
            if not m: continue
            t=m.group(4).split(' ')
            if '##' not in t: continue
            ch=[];i=0
            while i<len(t):
                if i+1<len(t) and t[i+1]=='##' and t[i]!='##':
                    s=i
                    while i+1<len(t) and t[i+1]=='##': i+=2
                    ch.append((s,i))
                i+=1
            ch=[(s,x) for s,x in ch if s>=2 and t[s-1]=='::']
            if ch: D[m.group(1)]=dict(name=m.group(2),body=m.group(4)[:300],ch=ch,params={},toks=t[:200],exps=0,empty={},full=[0]*len(ch),part=[0]*len(ch),shapes={})
        elif l.startswith('param '):
            m=re.match(r'param (\S+) (\d+) (\S+) \S+ uses (.*)$',l)
            if m and m.group(1) in D:
                for u in re.findall(r'b(\d+)',m.group(4)): D[m.group(1)]['params'][u]=int(m.group(2))
        elif l.startswith('exp '):
            m=re.match(r'exp (\S+) (\S+) def (\S+) .*?(?:args (.*))?$',l)
            if m and m.group(3) in D:
                d=D[m.group(3)]; d['exps']+=1
                n={int(x):int(y) for x,y in re.findall(r'(?:^| )a(\d+)=\S+/(\d+)(?= |$)',m.group(4) or '')}
                for k,(s,x) in enumerate(d['ch']):
                    ops=''.join('T' if str(q) not in d['params'] else ('E' if n.get(d['params'][str(q)],0)==0 else 'A') for q in range(s,x+1,2))
                    d['shapes'][f'{k}:{ops}']=d['shapes'].get(f'{k}:{ops}',0)+1
        elif ' error: ' in l: err+=1
        elif l.startswith('record '): done=l.strip()
    p.wait()
    for d in D.values(): d.pop('toks')
    json.dump(dict(file=f,rc=p.returncode,err=err,record=done,defs={k:v for k,v in D.items() if v['exps']}),open(o+'.t','w')); os.rename(o+'.t',o); return p.returncode
if __name__=='__main__':
    from concurrent.futures import ThreadPoolExecutor
    os.makedirs(OUT,exist_ok=True)
    d=json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json')); s=sys.argv[1] if len(sys.argv)>1 else ''
    d=[x for x in d if s in x['file']]; print(len(d),flush=True)
    with ThreadPoolExecutor(int(sys.argv[2]) if len(sys.argv)>2 else 1) as ex: r=list(ex.map(one,d))
    print('SCANDONE',len(r),'nonzero',sum(1 for x in r if x))
