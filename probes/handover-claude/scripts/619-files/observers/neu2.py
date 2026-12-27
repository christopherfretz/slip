exec(open('neu.py').read().split("L='struct Later;'")[0].replace("P=load('fail')",'pass').rsplit(';',1)[0]) if 0 else None
import sys,collections
from concurrent.futures import ThreadPoolExecutor
sys.argv=['sm.py','zz','x','ver','none']; exec(open('$BUILD/619-scratch/a/sm.py').read().split('jobs=[')[0])
import stop,norow
V={}
def add(name,q,*reps):
    d,p=q[:2]; e,f=d,p
    for a,b in reps: assert a in d+p,(name,a); e=e.replace(a,b); f=f.replace(a,b)
    V[name]=((d,p),(e,f))
T=load('twins'); add('poi_adl',T['adl_poi_adl'],('char ov(G);',''),('struct G { };','struct G { }; char ov(G);')); add('adl_complete',T['adl_complete'],('struct F { };\n',''),('struct F;','struct F { };'))
F=load('fail')
FR=('friend constexpr int flag(Tag) { return 1; }','int pad;')
for k in('friend_direct','friend_nested'): add(k,F['sa-'+k],('friend constexpr int flag(Tag) { return 1; }',''),('friend constexpr int flag(Tag);',''),('struct Tag {','struct Tag;constexpr int flag(Tag);struct Tag {'),('template <class T> struct K ','constexpr int flag(Tag) { return 1; }\ntemplate <class T> struct K '))
i2=load('inner4'); n='var-cfail-fi-wrong'; add('fi '+n,i2[n],('friend constexpr int flag(Tag) { return 1; }',''),('friend constexpr int flag(Tag);',''),('template <class T> struct Inj','constexpr int flag(Tag) { return 1; }\ntemplate <class T> struct Inj'))
g='friend constexpr int flag(Tag) { return 1; }'
for s,n in(('norow','friend/neg-arr/plus'),('inner8',next(x for x in load('inner8') if 'bcp-wrong' in x)),('inner9',next(x for x in load('inner9') if 'det' in x and 'wrong' in x)),('inner9',next(x for x in load('inner9') if 'noexf' in x and 'wrong' in x))): add(s+' '+n,load(s)[n],(g,''),('constexpr int flag(Tag);','constexpr int flag(Tag) { return 1; }'))
for s,n,a,b in(('inner','dta-fail-sm-wrong','(n = sizeof(T) == 4 ? 50 : 7)','sizeof(T)'),('inner','dta-fail-vt-wrong','(n = sizeof(T) == 4 ? 50 : 7)','sizeof(T)'),('inner6','free-dta-fail-sm-wrong','(n = sizeof(T) == 4 ? 50 : 7)','sizeof(T)'),('norow','start/neg-arr/plus','(n = sizeof(T) == 4 ? 7 : 50)','sizeof(T)')): add(s+' '+n,load(s)[n],(a,b))
for s,n in(('forms','flip-not'),('ctad','use'),('ctad','guide')):
    q=load(s)[n]; add(s+' '+n,q,('namespace acme { template','namespace other { template'))
def run(j):
    k,i,(d,p)=j; w=pathlib.Path(f'$BUILD/619-scratch/obs/x_{re.sub(chr(92)+"W","_",k)}_{i}')
    for q in('s','post','dep'): (w/q).mkdir(parents=True,exist_ok=True)
    (w/'dep/d.h').write_text(d); (w/'s/m.cpp').write_text('#include "d.h"\n'+p); (w/'post/m.cpp').write_text('#include "d.h"\n'+p.replace('legacy','acme'))
    o=[(c,[val(w,q,c,'c++20') for q in('s','post')]) for c in('clang++-19','g++-14')]; shutil.rmtree(w); return k,i,o
with ThreadPoolExecutor(6) as e:
    for k,i,o in e.map(run,[(k,i,v) for k,(a,b) in V.items() for i,v in((0,a),(1,b))]): print(k,'neutral' if i else 'as is',o)
