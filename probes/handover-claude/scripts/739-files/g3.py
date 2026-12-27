# g1.py <out> <name=bin,..> <modes eng,lad,ord> <stds> [regex]: friends of a dependency's template (or class, function) that the owned header declares ahead
# line: program std mode bin  values clang++-19/g++-13 before -> after | files published | stop | the friend line(s) of the image | exit
import sys,os,json,subprocess,shutil,re
from concurrent.futures import ThreadPoolExecutor
MODE={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}; CC=['clang++-19','g++-13']
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
P={}
G='public: template <class X> static auto p(X x, int) -> decltype(x.s) { return x.s; } template <class X> static int p(X, long) { return 9; } '
# form: ahead (owned declaration), friend, dependency's definition, use
FORM={
 'cls':('template <class V> class Storage;','friend class Storage<Text>;','template <class V> class Storage { '+G+'static int get() { return p(V(), 0); } };','legacy::Storage<legacy::Text>::get()'),
 'clsq':('template <class V> class Storage;','friend class legacy::Storage<Text>;','template <class V> class Storage { '+G+'static int get() { return p(V(), 0); } };','legacy::Storage<legacy::Text>::get()'),
 'clst':('template <class V> class Storage;','template <class V> friend class Storage;','template <class V> class Storage { '+G+'static int get() { return p(V(), 0); } };','legacy::Storage<legacy::Text>::get()'),
 'plain':('class K;','friend class K;','class K { '+G+'template <class V> static int get() { return p(V(), 0); } };','legacy::K::get<legacy::Text>()'),
 'fnspec':('template <class V> int get(V);','friend int get<>(Text);','template <class V> int get(V x) { return x.s; }','legacy::get(legacy::Text())'),
 'fnspecx':('template <class V> int get(V);','friend int get<Text>(Text);','template <class V> int get(V x) { return x.s; }','legacy::get<legacy::Text>(legacy::Text())'),
 'fntmpl':('template <class V> int get(V);','template <class V> friend int get(V);','template <class V> int get(V x) { return x.s; }','legacy::get(legacy::Text())'),
}
def cls(fr): return 'class Text { '+fr+' int s = 7; public: Text() {} };'
B4='#include "dep/d.h"\n#include "op.h"\n'; AF='#include "op.h"\n#include "dep/d.h"\n'; NO='#include "op.h"\n'
def ns(t,n='legacy'): return 'namespace '+n+' { '+t+' }\n'
def add(n,dep,op,mains):
  P[n]={'dep/d.h':'#pragma once\n'+dep,'op.h':'#pragma once\n'+op,**mains}
def build():
  for f,(ah,fr,de,use) in FORM.items():
    u='int main() { return '+use+'; }\n'; n='int main() { legacy::Text t; (void)t; return 7; }\n'; r=NO+'int other() { legacy::Text t; (void)t; return 0; }\n'
    op=ns(ah+' '+cls(fr))
    add(f+'-after-used',ns(de),op,{'m.cpp':AF+u}); add(f+'-after-unused',ns(de),op,{'m.cpp':AF+n})
    add(f+'-before-used',ns(de),op,{'m.cpp':B4+u}); add(f+'-before-unused',ns(de),op,{'m.cpp':B4+n})
    add(f+'-two-readers',ns(de),op,{'m.cpp':B4+u,'b.cpp':r}); add(f+'-two-after',ns(de),op,{'m.cpp':AF+u,'b.cpp':r})
    # the dependency declares it ahead too, and defines it in another header
    add(f+'-both-ahead',ns(ah),op,{'dep/e.h':'#pragma once\n'+ns(de),'m.cpp':'#include "op.h"\n#include "dep/d.h"\n#include "dep/e.h"\n'+u,'b.cpp':r}); 
    # ours: no dependency declares it
    add(f+'-ours',ns('struct Dep { };'),op,{'own.h':'#pragma once\n#include "op.h"\n'+ns(de),'m.cpp':'#include "dep/d.h"\n#include "own.h"\n'+u,'b.cpp':r})
    # the owned file defines it, the dependency only declares it ahead
    add(f+'-owned-def',ns(ah),op,{'own.h':'#pragma once\n#include "op.h"\n'+ns(de),'m.cpp':'#include "dep/d.h"\n#include "own.h"\n'+u,'b.cpp':r})
    # nobody defines it, one reader only: the header's declaration alone
    add(f+'-alone',ns('struct Dep { };'),op,{'m.cpp':NO+n})
    # wrong twins: another template of that name in reach of the moved class
    bad=de.replace('x.s','9').replace('p(V(), 0)','9')
    add(f+'-tw-dest',ns(de)+ns(bad,'acme'),op,{'m.cpp':B4+u,'b.cpp':r})
    add(f+'-tw-dest-ahead',ns(de)+ns(ah,'acme'),op,{'m.cpp':B4+u,'b.cpp':r})
    add(f+'-tw-near',ns(de)+'namespace acme { '+ns(bad).strip()+' }\n',op,{'m.cpp':B4+u.replace('legacy::','::legacy::'),'b.cpp':r})
    add(f+'-tw-inline',ns('inline namespace v1 { '+de+' }'),ns('inline namespace v1 { '+ah+' } '+cls(fr)),{'m.cpp':B4+u,'b.cpp':r})
    if f in('cls','fnspec','plain'):
      add(f+'-tw-using','namespace impl { '+de+' }\n'+ns('using impl::'+{'cls':'Storage','fnspec':'get','plain':'K'}[f]+';'),'namespace impl { '+ah+' }\n'+ns('using impl::'+{'cls':'Storage','fnspec':'get','plain':'K'}[f]+'; '+cls(fr)),{'m.cpp':B4+u,'b.cpp':r})
    add(f+'-tw-view',ns(de),'#ifndef NS\n#define NS legacy\n#endif\nnamespace NS { '+ah+' '+cls(fr)+' }\n',{'m.cpp':B4+u,'b.cpp':'#define NS other\n#include "op.h"\nint oth() { other::Text t; (void)t; return 0; }\n'})
  de=FORM['cls'][2]; u='int main() { return legacy::Storage<legacy::Text>::get(); }\n'
  # a member of a specialization needs the definition before the class
  add('mem-seen',ns(de),'#include "dep/d.h"\n'+ns('template <class V> class Storage; class Text; '+cls('friend int Storage<Text>::get();').replace('s = 7','s = 7')),{'m.cpp':NO+'int main() { return legacy::Storage<legacy::Text>::get(); }\n','b.cpp':NO+'int other() { return sizeof(legacy::Text); }\n'})
  P['mem-seen']['dep/d.h']='#pragma once\n'+ns('template <class V> class Storage { public: static int get() { return V().s; } };')
  # partial specialization pattern: ill-formed
  add('partial',ns(de),ns(FORM['cls'][0]+' '+cls('template <class U> friend class Storage<U *>;')),{'m.cpp':B4+'int main() { return 7; }\n'})
  # explicit specialization that an owned file adds, partial specialization in the dependency
  add('expl-owned',ns(de),ns(FORM['cls'][0]+' '+cls(FORM['cls'][1])),{'m.cpp':B4+ns('template <> class Storage<Text> { public: static int get() { return Text().s; } };')+u,'b.cpp':NO+'int other() { legacy::Text t; (void)t; return 0; }\n'})
  add('partial-dep',ns('template <class V> class Storage { public: static int get() { return 9; } }; template <class V> class Storage<V *> { public: static int get() { return V().s; } };'),ns(FORM['cls'][0]+' '+cls('friend class Storage<Text *>;')),{'m.cpp':B4+u.replace('Text>','Text *>'),'b.cpp':NO+'int other() { legacy::Text t; (void)t; return 0; }\n'})
  # followers of the class: a second class names it
  add('follow',ns(de),ns(FORM['cls'][0]+' '+cls(FORM['cls'][1])+' struct Next { Text *t; Text f(); };'),{'m.cpp':B4+u,'b.cpp':NO+'int other() { legacy::Next n; n.t = 0; return n.t ? 1 : 0; }\n'})
  # class template as the befriending class
  add('intmpl',ns(de),ns(FORM['cls'][0]+' template <class T> class TextT { friend class Storage<TextT<T>>; int s = 7; public: TextT() {} }; using Text = TextT<int>;'),{'m.cpp':B4+u,'b.cpp':NO+'int other() { legacy::Text t; (void)t; return 0; }\n'})
  S,F1,D1,U1=FORM['cls'][0],FORM['cls'][1],FORM['cls'][2],FORM['cls'][3]
  um='int main() { return '+U1+'; }\n'; rd=NO+'int other() { legacy::Text t; (void)t; return 0; }\n'
  # nothing declares it ahead in the owned header: the reader without the dependency lets the friend line introduce it
  add('noahead',ns(FORM['plain'][2]),ns(cls('friend class K;')),{'m.cpp':B4+'int main() { return legacy::K::get<legacy::Text>(); }\n','b.cpp':rd})
  # the name comes from a macro in one friend line and from the text in another one
  add('macro',ns(D1),'#define FR(x) friend class x\n'+ns(S+' '+cls('FR(Storage<Text>);')),{'m.cpp':B4+um,'b.cpp':rd})
  add('macro-and-text',ns(D1),'#define FR(x) friend class x\n'+ns(S+' '+cls('FR(Storage<Text>); '+F1)),{'m.cpp':B4+um,'b.cpp':rd})
  # an owned partial specialization is the one used
  add('partial-owned',ns(D1),ns(S+' '+cls('friend class Storage<Text *>;')),{'own.h':'#pragma once\n#include "op.h"\n'+ns('template <class V> class Storage<V *> { public: static int get() { return V().s; } };'),'m.cpp':'#include "dep/d.h"\n#include "own.h"\n'+um.replace('Text>','Text *>'),'b.cpp':rd})
  # the class is in a namespace below
  add('nested-ns',ns(D1),ns(S+' namespace in { '+cls(F1)+' }'),{'m.cpp':B4+um.replace('legacy::Text','legacy::in::Text'),'b.cpp':rd.replace('legacy::Text','legacy::in::Text')})
  # the destination has the name through a using-declaration of the dependency
  add('tw-dest-using',ns(D1)+'namespace acme { using legacy::Storage; }\n',ns(S+' '+cls(F1)),{'m.cpp':B4+um,'b.cpp':rd})
  # the destination's template of that name is declared after the class, in one reader
  add('tw-dest-later',ns(D1)+ns(D1.replace('x.s','9').replace('p(V(), 0)','9'),'acme'),ns(S+' '+cls(F1)),{'m.cpp':AF+um,'b.cpp':rd})
  # only the reader without the definition has the other template
  add('tw-dest-other-reader',ns(D1),ns(S+' '+cls(F1)),{'dep/o.h':ns(D1.replace('x.s','9').replace('p(V(), 0)','9'),'acme'),'m.cpp':B4+um,'b.cpp':'#include "dep/o.h"\n'+rd})
  # an owned explicit specialization in one reader only, the friend of two classes
  add('two-classes',ns(D1),ns(S+' '+cls(F1)+' class Second { friend class Storage<Second>; int s = 7; public: Second() {} };'),{'m.cpp':B4+'int main() { return legacy::Storage<legacy::Second>::get(); }\n','b.cpp':rd})
  # two classes of one friend: one stays for another reason
  add('one-stays',ns('class Text; '+D1),ns(S+' '+cls(F1)+' class Second { friend class Storage<Second>; int s = 7; public: Second() {} };'),{'m.cpp':B4+'int main() { return legacy::Storage<legacy::Second>::get() + legacy::Storage<legacy::Text>::get() - 7; }\n','b.cpp':rd})
  # a chain of LLVM's MDString: the class is used by followers, the storage is made by a map
  add('mdstring',ns('template <class V> class Entry; '+D1+' template <class V> class Map { public: Storage<V> *e = nullptr; int go() { return Storage<V>::get(); } };'),ns(S+' '+cls(F1)+' class Node { friend class Text; Text *t = nullptr; public: int go(); };'),{'m.cpp':B4+ns('int Node::go() { return Map<Text>().go(); }')+'int main() { return legacy::Node().go(); }\n','b.cpp':rd})
  # the dependency names the friend only where no path finds it
  gd='struct D9 { template <class V> static int v(V x) { return x.s; } };'; GF='int g();'
  gc='namespace legacy { int g() { return Text().s; } }\n'
  for nm,dp in (('block','inline int call() { extern int g(); return g(); }'),('friend','struct Dep { friend int g(); };')):
   for o,ah9 in (('only',''),('and-owned','int g(); ')):
    for rn,ex in (('one',{}),('two',{'b.cpp':rd})):
     add('nopath-'+nm+'-'+o+'-'+rn,ns(dp),ns(ah9+cls('friend int g();')),{'m.cpp':B4+gc+'int main() { return legacy::g(); }\n',**ex})
  for nm,dp in (('friend','struct Dep { template <class V> friend class Storage; };'),):
   for o,ah9 in (('only',''),('and-owned',S+' ')):
    for k,fl in (('tmpl','template <class V> friend class Storage;'),('spec',F1)):
     if k=='spec' and o=='only': continue
     for rn,ex in (('one',{}),('two',{'b.cpp':rd})):
      add('nopath-'+nm+'-'+k+'-'+o+'-'+rn,ns(dp),ns(ah9+cls(fl)),{'m.cpp':B4+ns(D1)+um,**ex})
  # an owned friend that stays for its own reason: its own friend line comes from a macro and names the dependency's class
  D='#define FR(x) friend class x\n'
  for nm,ah9,fd,df,us in (
    ('cls','class Dep; class K;','friend class K;','class K { FR(Dep); int q = 1; public: template <class V> static int get() { V x; return x.s; } };','legacy::K::get<legacy::Text>()'),
    ('spec','class Dep; template <class V> class K;','friend class K<Text>;','template <class V> class K { FR(Dep); int q = 1; public: static int get() { V x; return x.s; } };','legacy::K<legacy::Text>::get()')):
   add('held-'+nm,ns('class Dep { public: template <class V> static int d() { V x; return x.q; } };'),D+ns(ah9+' '+cls(fd)),{'own.h':'#pragma once\n#include "dep/d.h"\n#include "op.h"\n'+ns(df),'m.cpp':'#include "own.h"\nint main() { return '+us+'; }\n','b.cpp':rd})
   add('held-'+nm+'-one',ns('class Dep { public: template <class V> static int d() { V x; return x.q; } };'),D+ns(ah9+' '+cls(fd)),{'own.h':'#pragma once\n#include "dep/d.h"\n#include "op.h"\n'+ns(df),'m.cpp':'#include "own.h"\nint main() { return '+us+'; }\n'})
  for nm,fd,dd in (('plain',FORM['plain'][1],FORM['plain'][2]),('tmpl','template <class V> friend class Storage;',FORM['cls'][2]),('fntmpl',FORM['fntmpl'][1],FORM['fntmpl'][2])):
   us={'plain':FORM['plain'][3],'tmpl':U1,'fntmpl':FORM['fntmpl'][3]}[nm]
   for o,hd in (('before',B4),('after',AF)):
    um2='int main() { return '+us+'; }\n'
    add('na-'+nm+'-'+o,ns(dd),ns(cls(fd)),{'m.cpp':hd+um2,'b.cpp':rd})
    add('na-'+nm+'-'+o+'-one',ns(dd),ns(cls(fd)),{'m.cpp':hd+um2})
  for f in ('fnspec','fntmpl','cls'):
   (st,fr,de,us)=FORM[f]; ba=de.replace('x.s','9').replace('p(V(), 0)','9')
   add(f+'-near-one',ns(de)+'namespace acme { '+ns(ba).strip()+' }\n',ns(st+' '+cls(fr)),{'m.cpp':B4+'int main() { return '+us.replace('legacy::','::legacy::')+'; }\n'})
  add('keyless',ns('template <class T> requires (sizeof([] { return 0; }) > 0) int rf(T t) { return t.s; }'),ns(cls('friend int rf<>(Text);')),{'m.cpp':B4+'int main() { return legacy::rf(legacy::Text()); }\n'})
  add('keyless-two',ns('template <class T> requires (sizeof([] { return 0; }) > 0) int rf(T t) { return t.s; }'),'#include "dep/d.h"\n'+ns(cls('friend int rf<>(Text);')),{'m.cpp':NO+'int main() { return legacy::rf(legacy::Text()); }\n','b.cpp':rd})
  add('keyless-cls',ns('template <class V> requires (sizeof([] { return 0; }) > 0) class Storage { public: static int get() { return V().s; } };'),ns(cls('friend class Storage<Text>;')),{'m.cpp':B4+um})
  add('keyless-cls3',ns('template <class V> requires (sizeof([] { return 0; }) > 0) class Storage { public: static int get() { return V().s; } };'),ns(cls('friend class legacy::Storage<Text>;')),{'m.cpp':B4+um})
  add('keyless-owner',ns('class K { public: template <class V> static int get() { return V().s; } };'),ns('template <class T> requires (sizeof([] { return 0; }) > 0) class TT { friend class K; int s = 7; public: TT() {} };'),{'m.cpp':B4+'int main() { return legacy::K::get<legacy::TT<int>>(); }\n'})
  KD=FORM['plain'][2]; um3='int main() { return legacy::K::get<legacy::Text>(); }\n'
  for q,e9 in (('mix-befriended','dep/b.h'),('mix-block',''),('mix-none','')):
    if q=='mix-block':
      add(q,ns('int g();'),ns(cls('friend int g();')),{'dep/b.h':'#pragma once\n'+ns('inline int call() { extern int g(); return g(); }'),'g.cpp':B4+ns('int g() { return Text().s; }'),'m.cpp':B4+'int main() { return legacy::g(); }\n','b.cpp':'#include "dep/b.h"\n'+rd})
    else: add(q,ns(KD),ns(cls('friend class K;')),{'dep/b.h':'#pragma once\n'+ns('struct D { friend class K; };'),'m.cpp':B4+um3,'b.cpp':('#include "dep/b.h"\n' if e9 else '')+rd})
  for q,hd in (('before',B4),('after',AF)):
    add('inst-plain-'+q,ns('int h();'),ns('template <class Q> class TextT { friend int h(); int s = 7; public: TextT() {} }; using Text = TextT<int>;'),{'m.cpp':hd+ns('int h() { return Text().s; }')+'int main() { return legacy::h(); }\n','b.cpp':B4+'int o2() { legacy::Text t; (void)t; return 0; }\n'})
def val(cc,std,root,exe):
  r=subprocess.run([cc,'-std='+std,'-I'+root,'-w']+sorted(f for f in os.listdir(root) if f.endswith('.cpp'))+['-o',exe],cwd=root,capture_output=True,text=True)
  return 'CE' if r.returncode else str(subprocess.run([exe]).returncode)
def one(t):
  n,std,mode,(w,exe)=t; e2=dict(env); exe,*x9=exe.split('@'); e2.update({'T739':x9[0]} if x9 else {}); d=f'{OUT}/{n}-{std}-{mode}-{w}'; shutil.rmtree(d,ignore_errors=True); s=d+'/src'
  F=dict(P[n]); F['z.cpp']='namespace legacy { inline int o() { return 3; } }\nint z() { return legacy::o(); }\n'
  for p,x in F.items(): os.makedirs(os.path.dirname(f'{s}/{p}'),exist_ok=True); open(f'{s}/{p}','w').write(x)
  json.dump([{'directory':s,'file':f'{s}/{p}','arguments':['clang++-19','-I'+s,'-std='+std,'-c',f'{s}/{p}']} for p in F if p.endswith('.cpp')],open(d+'/cdb.json','w'))
  x=subprocess.run(['nice',exe,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','1','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p']+MODE[mode]+os.environ.get('XOPT','').split(),capture_output=True,text=True,env=e2)
  open(d+'/err','w').write(x.stderr); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
  a=[val(c,std,s,'$BUILD/739-scratch/x/'+os.path.basename(d)) for c in CC]; post=['-']*2; fr=''
  if p:
    shutil.copytree(s,d+'/g'); q=subprocess.run(['patch','-p0','-s'],cwd=d+'/g',input=p,text=True,capture_output=True); post=['PATCH']*2 if q.returncode else [val(c,std,d+'/g','$BUILD/739-scratch/x/'+os.path.basename(d)) for c in CC]
    t=open(d+'/g/op.h').read(); fr=' ; '.join(re.findall(r'(?:template <class \w+> )?friend [^;]*;',t))
    m=re.search(r'class Text\w* \{',t); before=t[:m.start()] if m else ''; o=re.findall(r'namespace (\w+) \{',before); fr=('MOVES ' if o and o[-1]=='acme' else 'stays ')+fr
  try: st=json.load(open(d+'/q'))['stop_reason']
  except Exception: st='EXIT '+x.stderr.strip()[-200:].replace('\n',' ')
  files=','.join(sorted(set(re.findall(r'^\+\+\+ (\S+)',p,re.M))))
  keep=os.environ.get('KEEP')
  if not keep: shutil.rmtree(d+'/st',ignore_errors=True)
  l=f"{n} {std} {mode} {w} {'/'.join(a)} -> {'/'.join(post)} | {files or '-'} | {st} | {fr or '-'} | {x.returncode}"
  if not keep and not os.environ.get('SRC'): shutil.rmtree(d,ignore_errors=True)
  return l
if __name__=='__main__':
  build(); OUT='/dev/shm/w739/'+sys.argv[1]; bins=[b.split('=') for b in sys.argv[2].split(',')]; rx=sys.argv[5] if len(sys.argv)>5 else ''
  T=[(n,s,m,b) for n in P if re.search(rx,n) for s in sys.argv[4].split(',') for m in sys.argv[3].split(',') for b in bins]
  with ThreadPoolExecutor(8) as ex:
    for l in ex.map(one,T): print(l,flush=True)
