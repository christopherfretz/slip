P={}
A='template <class T> struct A {};\n'
DECL={'dir':('namespace legacy { struct B { int m() { return 4; } }; }\n','legacy::B'),
 'in':('namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n','legacy::In::Base'),
 'inl':('namespace legacy {\nnamespace In {\nstruct Base { int m() { return 4; } };\n}\n}\n','legacy::In::Base'),
 'ud':('namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\nnamespace legacy { using namespace In; }\n','legacy::In::Base')}
WR={'ck':('#define CK(x) ((x) ? (x) : 0)\n','CK(%O%B::m())'),
 'id':('#define ID(x) x\n','ID(%O%B::m())'),
 'str':('#define LOG(x) (sizeof(#x) > 1 ? (x) : 0)\n','LOG(%O%B::m())'),
 'q':('#define Q %B\n','%OQ::m()'),
 'call':('#define CALL %O%B::m()\n','CALL'),
 'file':('','%O%B::m()')}
def carrier(c,decl,b,df,w,o):
  df=df.replace('%O',o).replace('%B',b); w=w.replace('%O',o).replace('%B',b)
  if c=='this': return decl+A+df+f'template <class T> struct C : A<T>, {b} {{ int g() {{ return {w}; }} }};\nint main() {{ return C<int>{{}}.g(); }}\n'
  if c=='local': return decl+df+f'template <class T> int g(T) {{ struct L : {b} {{}} l; return {w}; }}\nint main() {{ return g(1); }}\n'
  if c=='member': return decl+A+df+f'template <class T> struct C : A<T> {{ struct L : {b} {{}}; int g() {{ L l; return {w}; }} }};\nint main() {{ return C<int>{{}}.g(); }}\n'
  if c=='plain': return decl+df+f'struct C : {b} {{ int g() {{ return {w}; }} }};\nint main() {{ return C{{}}.g(); }}\n'
for dn,(decl,b) in DECL.items():
  for wn,(df,w) in WR.items():
    for c in ('this','local','member','plain'):
      P[f'f-{dn}-{wn}-{c}']={'m.cpp':carrier(c,decl,b,df,w,'l.' if c in('local','member') else 'this->')}
# two files: the class in an owned header, macro in another; two readers
H='#pragma once\n'
def two(decl,df,cls,main,extra={}): return dict({'own.h':H+decl,'mac.h':H+df,'c.h':H+'#include "own.h"\n#include "mac.h"\n'+A+cls,'m.cpp':'#include "c.h"\n'+main,'b.cpp':'#include "c.h"\nint b() { return C<long>{}.g(); }\n'},**extra)
D0=DECL['dir'][0]; M0='int main() { return C<int>{}.g(); }\n'
for wn,(df,w) in WR.items():
  P[f'h-{wn}']=two(D0,df.replace('%O','this->').replace('%B','legacy::B'),'template <class T> struct C : A<T>, legacy::B { int g() { return '+w.replace('%O','this->').replace('%B','legacy::B')+'; } };\n',M0)
CALL='#define CALL this->legacy::B::m()\n'; Q='#define Q legacy::B\n'; CK=WR['ck'][0]
OB='namespace legacy { struct B { int m() { return 4; } }; struct OB { int m() { return 50; } }; }\n'
C1='template <class T> struct C : A<T>, legacy::B { int g() { return %s; } };\n'
MM='int main() { return C<int>{}.g() + D<int>{}.g(); }\n'
# one expansion where the class hides the namespace by a member of its own
HID='template <class T> struct D : A<T>, ::legacy::OB { struct legacy { typedef ::legacy::OB B; }; int g() { return %s; } };\n'
P['t-hid-call']={'m.cpp':OB+A+CALL+C1%'CALL'+HID%'CALL'+MM}
P['t-hid-q']={'m.cpp':OB+A+Q+C1%'this->Q::m()'+HID%'this->Q::m()'+MM}
P['t-hidfirst-call']={'m.cpp':OB+A+CALL+HID%'CALL'+C1%'CALL'+MM}
# one expansion where the class hides the DESTINATION
HAC='template <class T> struct D : A<T>, ::legacy::B, ::legacy::OB { struct acme { typedef ::legacy::OB B; }; int g() { return %s; } };\n'
for k,df,u in (('call',CALL,'CALL'),('q',Q,'this->Q::m()'),('ck',CK,'CK(this->legacy::B::m())')):
  P['t-hac-'+k]={'m.cpp':OB+A+df+C1%u+HAC%u+MM}
# the known base brings a member with the name of a namespace
KB='namespace legacy { struct OB { int m() { return 50; } }; struct B { struct acme { typedef OB B; }; int m() { return 4; } }; }\n'
for k,df,u in (('call',CALL,'CALL'),('ck',CK,'CK(this->legacy::B::m())')): P['t-kbac-'+k]={'m.cpp':KB+A+df+C1%u+M0}
# the qualifier means different bases by the namespace of the class
W='namespace X { namespace legacy { struct B { int m() { return 50; } }; }\ntemplate <class T> struct D : A<T>, legacy::B { int g() { return %s; } }; }\nusing X::D;\n'
for k,df,u in (('call',CALL,'CALL'),('q',Q,'this->Q::m()')): P['t-two-'+k]={'m.cpp':D0+A+df+C1%u+W%u+MM}
# dependent base brings acme / legacy
for nm in ('acme','legacy'):
  HB=f'namespace legacy {{ struct OB {{ int m() {{ return 50; }} }}; }}\nstruct Hides {{ struct {nm} {{ typedef ::legacy::OB B; }}; }};\ntemplate <class T> struct AH : T {{}};\n'
  for k,df,u in (('call',CALL,'CALL'),('ck',CK,'CK(this->legacy::B::m())'),('file','','this->legacy::B::m()')):
    P[f't-dep{nm}-{k}']={'m.cpp':D0+HB+df+f'template <class T> struct C : AH<T>, ::legacy::B, ::legacy::OB {{ int g() {{ return {u}; }} }};\nint main() {{ return C<Hides>{{}}.g(); }}\n'}
# an argument read by two scopes
TWO='#define TWO(x) template <class T> struct C : A<T>, legacy::B { int g() { return x; } }; template <class T> struct D : A<T>, legacy::B, legacy::OB { int g() { return x + 1; } };\n'
P['t-arg2same']={'m.cpp':OB+A+TWO+'TWO(this->legacy::B::m())\n'+MM}
TWOH='#define TWO(x) template <class T> struct C : A<T>, legacy::B { int g() { return x; } }; template <class T> struct D : A<T>, ::legacy::OB { struct legacy { typedef ::legacy::OB B; }; int g() { return x; } };\n'
P['t-arg2hid']={'m.cpp':OB+A+TWOH+'TWO(this->legacy::B::m())\n'+MM}
TWOA=TWOH.replace('A<T>, ::legacy::OB { struct legacy','A<T>, ::legacy::B, ::legacy::OB { struct acme')
P['t-arg2hac']={'m.cpp':OB+A+TWOA+'TWO(this->legacy::B::m())\n'+MM}
# strings and pastes
LEN='#define LOG(x) ((x) + int(sizeof(#x)))\n'
P['t-strlen']={'m.cpp':D0+A+LEN+C1%'LOG(this->legacy::B::m())'+M0}
P['t-strbody']={'m.cpp':D0+A+'#define S1(x) #x\n#define S(x) S1(x)\n'+Q+C1%'this->Q::m() + int(sizeof(S(Q)))'+M0}
P['t-pastearg']={'m.cpp':D0+A+'#define PA(n) this->legacy::n##B::m()\n'+C1%'PA()'+M0}
P['t-pasteroot']={'m.cpp':D0+A+'#define PR(n) this->leg##n::B::m()\n'+C1%'PR(acy)'+M0}
P['t-pastecopy']={'m.cpp':D0+A+'#define PC(n) this->n::B::m() + n##_v\nconstexpr int legacy_v = 0;\n'+C1%'PC(legacy)'+M0}
P['t-nest']={'m.cpp':D0+A+CALL+'#define ID(x) x\n#define O ID(CALL)\n'+C1%'O'+M0}
P['t-nestarg']={'m.cpp':D0+A+'#define ID(x) x\n#define CK(x) ((x) ? ID(x) : 0)\n'+C1%'CK(ID(this->legacy::B::m()))'+M0}
P['t-param']={'m.cpp':D0+A+'#define CP(b) this->legacy::b::m()\n'+C1%'CP(B)'+M0}
P['t-parns']={'m.cpp':D0+A+'#define CN(n) this->n::B::m()\n'+C1%'CN(legacy)'+M0}
P['t-parq']={'m.cpp':D0+A+'#define CQ(q) this->q::m()\n'+C1%'CQ(legacy::B)'+M0}
P['t-ro']={'dep/k.h':H+'#define CK(x) ((x) ? (x) : 0)\n','m.cpp':'#include "dep/k.h"\n'+D0+A+C1%'CK(this->legacy::B::m())'+M0}
P['t-robody']={'dep/k.h':H+CALL,'m.cpp':'#include "dep/k.h"\n'+D0+A+C1%'CALL'+M0}
P['t-rouse']={'own.h':H+D0+CALL,'dep/c.h':H+'template <class T> struct A2 {};\ntemplate <class T> struct D : A2<T>, legacy::B { int g() { return CALL; } };\n','m.cpp':'#include "own.h"\n#include "dep/c.h"\n'+A+C1%'CALL'+MM}
P['t-vaopt']={'m.cpp':D0+A+'#define VO(x, ...) (0 __VA_OPT__(+ x))\n'+C1%'VO(this->legacy::B::m(), 1)'+M0}
P['t-vargs']={'m.cpp':D0+A+'#define VA(...) (__VA_ARGS__)\n'+C1%'VA(this->legacy::B::m())'+M0}
P['t-undef']={'m.cpp':D0+A+CALL+C1%'CALL'+'#undef CALL\n#define CALL 1\n'+M0}
P['t-redef']={'m.cpp':D0+A+'#define Q legacy::B\n'+C1%'this->Q::m()'+'#undef Q\n#define Q int\n'+M0}
P['t-innerundef']={'m.cpp':D0+A+'#define NS legacy\n#define CALL this->NS::B::m()\n'+C1%'CALL'+'#undef NS\n#define NS other\n'+M0}
P['t-xmac']={'x.inc':'X(this->legacy::B::m())\n','m.cpp':D0+A+'template <class T> struct C : A<T>, legacy::B { int g() { int r = 0;\n#define X(e) r += e;\n#include "x.inc"\n#undef X\n#define X(e) r += 0 * (e);\n#include "x.inc"\n#undef X\nreturn r; } };\n'+M0}
P['t-twobody']={'m.cpp':D0+A+CALL+C1%'CALL'+'template <class T> struct D : A<T>, legacy::B { int g() { return CALL + 1; } };\n'+MM}
P['t-mixbody']={'m.cpp':D0+A+CALL+C1%'CALL'+'struct D0 : legacy::B { int g() { return CALL + 1; } };\ntemplate <class T> using D = D0;\n'+MM}
P['t-stay']={'m.cpp':D0+A+'namespace legacy { struct V { int v = 0; }; }\n'+CK+C1%'CK(this->legacy::B::m())'+'int main() { legacy::V v; return C<int>{}.g() + v.v; }\n'}

# same text, another entity: the qualifier by an unrooted text in two classes (argument, rule 2), and the class name beside a function of its name (body)
P['t-tag-q']={'m.cpp':'namespace legacy { struct B { int m() { return 4; } }; inline int B() { return 50; } }\n'+A+Q+'template <class T> struct C : A<T>, legacy::B { int g() { return this->Q::m() + Q(); } };\n'+M0}
# argument whose unrooted new text finds a namespace of the reader: X::acme
XA='namespace X { namespace acme { struct B { int m() { return 50; } }; }\ntemplate <class T> struct D : A<T>, ::legacy::B, acme::B { int g() { return %s; } }; }\nusing X::D;\n'
for k,df,u in (('call',CALL,'CALL'),('q',Q,'this->Q::m()'),('ck',CK,'CK(this->legacy::B::m())'),('file','','this->legacy::B::m()')):
  P['t-xacme-'+k]={'m.cpp':D0+A+df+C1%u+XA%u+MM}
P['t-xacme-arg2']={'m.cpp':D0+A+'#define TWO(x) template <class T> struct C : A<T>, legacy::B { int g() { return x; } }; namespace X { namespace acme { struct B { int m() { return 50; } }; } template <class T> struct D : A<T>, ::legacy::B, acme::B { int g() { return x; } }; } using X::D;\n'+'TWO(this->legacy::B::m())\n'+MM}
# two readers expand one owned body: in b.cpp the class hides the root
P['t-readers']={'mac.h':H+CALL+D0.replace('} };','} }; struct OB { int m() { return 50; } };'),'m.cpp':'#include "mac.h"\nint b();\n'+A+C1%'CALL'+'int main() { return C<int>{}.g() + b(); }\n','b.cpp':'#include "mac.h"\n'+A+HID%'CALL'+'int b() { return D<int>{}.g(); }\n'}
P['t-readers2']={'mac.h':H+Q+D0,'m.cpp':'#include "mac.h"\nint b();\n'+A+C1%'this->Q::m()'+'int main() { return C<int>{}.g() + b(); }\n','b.cpp':'#include "mac.h"\n'+A+W%'this->Q::m()'+'int b() { return D<int>{}.g(); }\n'}
# the two pinned known-wrong programs (definition-only binding is GCC's), by macro: k-<member>-<object>-<macro form>
_L='namespace legacy {\nstruct B { int m() { return 4; } };\nstruct OB { int m() { return 50; } };\n}\nstruct Hides : legacy::OB {\nstruct legacy { typedef ::legacy::OB B; };\n};\n'
_A='namespace legacy {\nstruct B { int m() { return 1; } };\nstruct OB { int m() { return 2; } };\ntypedef B Base;\n}\nstruct Hides { struct acme { typedef ::legacy::OB Base; }; };\n'
for mem,(dc,bs,nm) in {'legacy':(_L,'::legacy::B','B'),'acme':(_A,'legacy::B, legacy::OB','Base')}.items():
  for on,(cl,lo,ob) in {'ptr':('struct H { C *p; };','H h{this};','h.p->'),'ref':('struct H { C &r; };','H h{*this};','h.r.'),'this':('','','this->')}.items():
    for wn,(df,w) in dict(WR,file=('','%O%B::m()')).items():
      df1=df.replace('%O',ob).replace('%B','legacy::'+nm); w1=w.replace('%O',ob).replace('%B','legacy::'+nm)
      P[f'k-{mem}-{on}-{wn}']={'m.cpp':f'{dc}struct Plain {{}};\n{df1}template <class T> struct C : T, {bs} {{\n{cl}\nint g() {{\n{lo}\nreturn {w1};\n}}\n}};\nint main() {{ return C<Hides>{{}}.g(); }}\n'}
# one argument read by two scopes of one class: the second reads it where a local class / alias has the destination's (or the root's) name
G='template <class T> struct C : A<T>, ::legacy::B, ::legacy::OB { %s };\n'
for nm in ('acme','legacy'):
  P[f't-argblock-{nm}']={'m.cpp':OB+A+f'#define G(x) int g() {{ int a = x; {{ struct {nm} {{ typedef ::legacy::OB B; }}; a += x; }} return a; }}\n'+G%'G(this->legacy::B::m())'+M0}
  P[f't-argblock2-{nm}']={'m.cpp':OB+A+f'#define G(x) int g() {{ int a = 0; {{ struct {nm} {{ typedef ::legacy::OB B; }}; a += x; }} a += x; return a; }}\n'+G%'G(this->legacy::B::m())'+M0}
  P[f't-bodyblock-{nm}']={'m.cpp':OB+A+CALL+G%f'int g() {{ int a = CALL; {{ struct {nm} {{ typedef ::legacy::OB B; }}; a += CALL; }} return a; }}'+M0}
  P[f't-fileblock-{nm}']={'m.cpp':OB+A+G%f'int g() {{ int a = this->legacy::B::m(); {{ struct {nm} {{ typedef ::legacy::OB B; }}; a += this->legacy::B::m(); }} return a; }}'+M0}
# body in one certified and one definition-only use; a body whose qualifier heads a dependent tail
P['t-mixarg']={'m.cpp':OB+A+'#define G(x) int g() { return x; }\n#define TWO(x) struct D0 : legacy::B { G(x + 1) }; template <class T> struct C : A<T>, legacy::B { G(x) };\n'+'TWO(this->legacy::B::m())\ntemplate <class T> using D = D0;\n'+MM}
P['t-callfile']={'m.cpp':D0+A+CALL+'template <class T> struct C : A<T>, legacy::B { int g() { return CALL + this->legacy::B::m(); } };\n'+M0}
R='namespace legacy { struct V { int v = 0; }; inline int w(V v) { return v.v; } }\n'
for wn in ('ck','call','q'):
  df,w=[x.replace('%O','this->').replace('%B','legacy::B') for x in WR[wn]]
  cl='template <class T> struct C : A<T>, legacy::B { int g() { return '+w+'; } };\n'
  P[f's-other-{wn}']={'b.h':H+D0,'v.h':H+R,'m.cpp':'#include "b.h"\nint o();\n'+A+df+cl+'int main() { return C<int>{}.g() + o(); }\n','o.cpp':'#include "v.h"\nint o() { legacy::V v; return legacy::w(v); }\n'}
  P[f's-both-{wn}']={'b.h':H+D0,'v.h':H+R,'m.cpp':'#include "b.h"\n#include "v.h"\nint o();\n'+A+df+cl+'int main() { legacy::V v; return C<int>{}.g() + o() + legacy::w(v); }\n','o.cpp':'#include "v.h"\nint o() { legacy::V v; return legacy::w(v); }\n'}
  P[f's-one-{wn}']={'b.h':H+D0+R,'m.cpp':'#include "b.h"\nint o();\n'+A+df+cl+'int main() { return C<int>{}.g() + o(); }\n','o.cpp':'#include "b.h"\nint o() { legacy::V v; return legacy::w(v); }\n'}
# n-: each twin with no dependent base (C and D plain classes), to see which stays are WP-737's
for k in [k for k in P if k.startswith('t-')]:
  F={}; ok=False
  for f,x in P[k].items():
    for c,a in (('C','A'),('D','A'),('D','A2')):
      y=x.replace(f'template <class T> struct {c} : {a}<T>,',f'struct {c}0 :')
      if y!=x:
        ok=True; x=y
        if f.endswith('.cpp') : x=x.replace('int main',f'template <class> using {c} = {c}0;\nint main') if f'using {c} =' not in x else x
        if f=='b.cpp': x=x.replace('int b()',f'template <class> using {c} = {c}0;\nint b()',1)
        if f=='dep/c.h': x+=f'template <class> using {c} = {c}0;\n'
    x=x.replace('using X::D;','using D0 = X::D0;') if 'struct D0' in x and 'X' in x else x
    F[f]=x
  if ok: P['n'+k[1:]]=F
ch=H+'#include "own.h"\n'+A+C1%'CK(this->legacy::B::m())'
P['r-str']={'own.h':H+D0,'c.h':ch,'m.cpp':'#define CK(x) ((x) ? (x) : 0)\n#include "c.h"\nint b();\nint main() { return C<int>{}.g() + b(); }\n','b.cpp':'#define CK(x) int(sizeof(#x))\n#include "c.h"\nint b() { return C<char>{}.g(); }\n'}
P['r-drop']={'own.h':H+D0,'c.h':ch,'m.cpp':'#define CK(x) ((x) ? (x) : 0)\n#include "c.h"\nint b();\nint main() { return C<int>{}.g() + b(); }\n','b.cpp':'#define CK(x) 7\n#include "c.h"\nint b() { return C<char>{}.g(); }\n'}
for k,df,u in (('call',CALL,'CALL'),('ck',CK,'CK(this->legacy::B::m())')):
  P['r-hac-'+k]={'own.h':H+OB+df,'c.h':'#include "own.h"\ntemplate <class T> struct A {};\ntemplate <class T> struct CC : A<T>, ::legacy::B, ::legacy::OB {\n#ifdef HID\nstruct acme { typedef ::legacy::OB B; };\n#endif\nint g() { return '+u+'; } };\n','m.cpp':'#include "c.h"\nint b();\nint main() { return CC<int>{}.g() + b(); }\n','b.cpp':'#define HID\n#define CC CD\n#include "c.h"\nint b() { return CD<int>{}.g(); }\n'}
  P['r-hidroot-'+k]={f:x.replace('struct acme','struct legacy') for f,x in P['r-hac-'+k].items()}
P['r-ownro']={'own.h':H+D0+CALL,'dep/c.h':H+'template <class T> struct A2 {};\ntemplate <class T> struct D : A2<T>, legacy::B { int g() { return CALL; } };\n','m.cpp':'#include "own.h"\nint b();\n'+A+C1%'CALL'+'int main() { return C<int>{}.g() + b(); }\n','b.cpp':'#include "own.h"\n#include "dep/c.h"\nint b() { return D<int>{}.g(); }\n'}
def eobs(d,mu,cu,split=False):
  own=H+'namespace legacy { inline int f() { return 7; } struct T { int v; int g() const { return v; } }; }\n'+d+'\n'
  c='#include "own.h"\nnamespace other { namespace legacy { inline int f() { return 0; } struct T { int v; int g() const { return 0; } }; } '+cu+' }\nint c() { return other::q(); }\n'
  return {'own.h':own,'m.cpp':'#include "own.h"\nint c();\n'+mu+'int main() { return p() + c(); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::f(); }\n','c.cpp':c}
P['eo-call']=eobs('#define U() legacy::f()','int p() { return U(); }\n','int q() { return U(); }')
P['eo-type']=eobs('#define U() legacy::T','int p() { U() t{7}; return t.g(); }\n','int q() { U() t{1}; return t.g(); }')
P['eo-using']=eobs('#define U() using legacy::f','U();\nint p() { return f(); }\n','namespace z { U(); int q() { return f(); } } using z::q;')
P['eo-tmpl']=eobs('#define U(T) legacy::f() + T(0)','template <class X> int p1() { return U(X); }\nint p() { return p1<int>(); }\n','template <class X> int q1() { return U(X); } int q() { return q1<int>(); }')
P['eo-file']={'own.h':P['eo-call']['own.h'].split('#define')[0],'x.inc':'inline int r() { return legacy::f(); }\n','m.cpp':'#include "own.h"\n#include "x.inc"\nint c();\nint main() { return r() + c(); }\n','b.cpp':P['eo-call']['b.cpp'],'c.cpp':'#include "own.h"\nnamespace other { namespace legacy { inline int f() { return 0; } }\n#include "x.inc"\n}\nint c() { return other::r(); }\n'}
P['eo-unq']={'own.h':'namespace legacy { inline int f() { return 7; } struct T { int v; }; }\n#define U() f()\n','m.cpp':'#include "own.h"\nnamespace legacy { inline int r() { return U(); } }\nint c();\nint main() { legacy::T t{0}; return legacy::r() + c() + t.v; }\n','c.cpp':'#include "own.h"\nnamespace other { inline int f() { return 0; } inline int r() { return U(); } }\nint c() { return other::r(); }\n'}
P['eo-unqud']={'own.h':'namespace legacy { inline int f() { return 7; } struct T { int v; }; }\n#define U() f()\n','m.cpp':'#include "own.h"\nusing legacy::f;\ninline int r() { return U(); }\nint c();\nint main() { legacy::T t{0}; return r() + c() + t.v; }\n','c.cpp':P['eo-unq']['c.cpp']}
_B='namespace legacy {\nstruct B { int m() { return 4; } };\nstruct OB { int m() { return 50; } };\n}\ntemplate <class T> struct A {};\n'
_C='template <class T> struct C : A<T>, legacy::B { int g() { return %s; } };\n'
_D='template <class T> struct D : A<T>, ::legacy::B, ::legacy::OB { struct legacy { typedef ::legacy::OB B; };\nint g() { return %s; } };\n'
_M='int main() { return C<int>{}.g() + D<int>{}.g(); }\n'
P['z-body']={'m.cpp':_B+'#define CALL this->legacy::B::m()\n'+_C%'CALL'+_D%'CALL'+_M}
P['z-first']={'m.cpp':_B+'#define CALL this->legacy::B::m()\n'+_D%'CALL'+_C%'CALL'+_M}
P['z-arg']={'m.cpp':_B+'#define TWO(x) '+(_C%'x'+_D%'x').replace('\n',' ')+'\nTWO(this->legacy::B::m())\n'+_M}
