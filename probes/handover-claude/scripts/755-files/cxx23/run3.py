# run3.py <units.txt> <summary.json> <image dir> <out.json> <jobs>: version 3 of the comparison (compare3.py, its functions unchanged) over every command, one line as each ends;
# a `differs` is compared once more with `::mason::` read as `mason::` inside the image's string literals: `equal` then = class "leading ::"
import sys,re,json,time,collections,os
sys.path.insert(0,'$BUILD/755-scratch/cmpclos'); import compare3 as c
from concurrent.futures import ProcessPoolExecutor,as_completed
U,S,I,OUT,J=sys.argv[1:6]; R='$BUILD/corpus13gp/llvm'; c.MOVED=c.Moved(S,U)
print('moved names',len(c.MOVED.names)-len(c.MOVED.stay),'staying or mixed',len(c.MOVED.stay),'missing',c.MOVED.missing,flush=True); assert not c.MOVED.missing
real=c.compare; LIT=re.compile(r'(?m)^\t\.(?:string|ascii)\t.*$')
def one(j):
    keep=[]
    def cmp(a,b,m): keep[:]=[a,b]; return real(a,b,m)
    c.compare=cmp; f,v,i=c.unit(j); r=dict(file=f,verdict=v,info=i)
    if v in('differs','undecided'):  # both assembly texts are kept for a second pass
        n=re.sub(r'\W+','_',f.split('/src/')[-1])+'-'+__import__('hashlib').sha256(json.dumps(j[0],sort_keys=True).encode()).hexdigest()[:6]; os.makedirs('$BUILD/755-scratch/cmpclos/asm-image2',exist_ok=True)
        for w,t in zip(('source','image'),keep): open(f'$BUILD/755-scratch/cmpclos/asm-image2/{n}.{w}.s','w',errors='surrogateescape').write(t)
        r['asm']=n
    if v=='differs':
        a,b=keep; b2=LIT.sub(lambda m:re.sub(r'(?<![\w:>])::mason::','mason::',m[0]),b); w,k=real(a,b2,c.MOVED); r['cause']='leading ::' if w=='equal' else 'OTHER'; r['second']={x:y for x,y in k.items() if x!='changed_texts'}
    return r
if __name__=='__main__':
    img=[(R+'/src',I+'/src'),(R+'$BUILD',I+'$BUILD')]; db=json.load(open('$BUILD/755-scratch/db13gp-closure-all.json')); rows=[]
    with ProcessPoolExecutor(int(J)) as ex:
        for x in as_completed([ex.submit(one,(e,'g++-13',img,['-fno-lifetime-dse'])) for e in db]):
            r=x.result(); rows.append(r); i=r['info']
            if r['verdict']!='equal': print(r['verdict'],r.get('cause',''),r['file'].split('/src/')[-1],i.get('count',''),i.get('first') or i.get('error') or i.get('why'),*(['| second first:',r['second'].get('first')] if r.get('cause')=='OTHER' else []),sep='\t',flush=True)
    json.dump(dict(rows=rows,units=[[r['file'],r['verdict'],r['info']] for r in rows]),open(OUT,'w'))
    print('commands',len(rows),dict(collections.Counter((r['verdict'],r.get('cause','')) for r in rows)),'entities',sum(r['info'].get('entities',0) for r in rows))
    L=[r for r in rows if r.get('cause')=='leading ::']; print('leading ::  files',len({r['file'] for r in L}),'commands',len(L),'entities',sum(r['info']['count'] for r in L),'distinct entity names',len({n for r in L for n in r['info']['differing']}))
    print('nothing emitted that names a moved entity',sum(r['verdict']=='equal' and not r['info'].get('naming_moved') for r in rows))
