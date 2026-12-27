"""sa.py: as rf.py, for a dependent operator in a static_assert of a read-only class template that gains the owned operators"""
import re,os,sys
import g
from g import prog,ThreadPoolExecutor,go
P=g.P; P.clear(); g.R='$BUILD/hdr-scratch/g730/wsa'
OPS='''namespace legacy {
struct K { int k = 0; }; template <class T> struct V { T t; };
'''+''.join(f'constexpr bool operator{o}(K a, K b) {{ return a.k {o} b.k; }}\ntemplate <class T> constexpr bool operator{o}(const V<T> &a, const V<T> &b) {{ return a.t {o} b.t; }}\n' for o in('<','<=','>','>=','==','!='))+'}\n'
# the two real places, small
PI='''template <class T> struct Lim { static constexpr int digits = 8 * sizeof(T); };
template <class T> struct Traits { static constexpr int Avail = 3; };
template <class P, unsigned Bits, class Tr> struct Info {
  static_assert(Tr::Avail < Lim<unsigned long>::digits, "bits");
  static_assert(Bits <= Tr::Avail, "size");
  enum Mask : unsigned long { Shift = (unsigned long)Tr::Avail - Bits, Ptr = ~(unsigned long)(((long)1 << Tr::Avail) - 1) };
  static long get(long v) { return v & ~Ptr; }
};
template <class P, unsigned Bits, class I = unsigned, class Tr = Traits<P>> struct Pair { long v; int bits() const { return (int)Info<P, Bits, Tr>::get(v); } };
'''
SS='''template <unsigned Size_, class F> class Sizer { static_assert(Size_ <= F(~0U), "small"); public: enum { Size = Size_ }; };
template <unsigned N> constexpr int len(const char (&)[N]) { return Sizer<N, unsigned short>::Size; }
'''
P['right-pointer']=prog(OPS,PI,'int main() { return acme::Pair<int *, 2>{23}.bits() + legacy::K().k; }\n')
P['right-pointer-none']=prog(OPS,PI,'int main() { return 7 + legacy::K().k; }\n')
P['right-sizer']=prog(OPS,SS,'int main() { return acme::len("abcdef") + legacy::K().k; }\n')
P['right-sizer-none']=prog(OPS,SS,'int main() { return 7 + legacy::K().k; }\n')
P['right-owned']=prog(OPS,'template <class T> struct S { static_assert(T{} <= T{}, "x"); static constexpr int v = 7; };\n','int main() { return acme::S<legacy::K>::v + legacy::K().k; }\n')
# the assertion holds in both images; what it selects instantiates something with an effect
OT='namespace other { struct W { int w = 1; }; template <class T> constexpr bool operator<(T, int) { return true; } }\n'
REG='namespace legacy {\ninline int count = 5;\ntemplate <class T> struct Reg { static int r; };\ntemplate <class T> int Reg<T>::r = (count = 11);\n'
def reg(o): return REG+f'template <class T> constexpr bool operator{o}(other::W, T) {{ return &Reg<T>::r != nullptr; }}\ninline int get() {{ return count; }}\n}}\n'
SA='template <class T> struct S { static_assert(T{} < 1, "x"); static constexpr int v = 0; };\n'
RUN='int main() { return acme::S<other::W>::v + legacy::get(); }\n'
OTL=OT.replace('template <class T> constexpr bool operator<(T, int)','constexpr bool operator<(W, long)')
P['wrong-effect']=prog(reg('<'),SA,RUN,other=OTL)
P['wrong-effect-pick']=prog(reg('<'),'constexpr bool one(bool) { return true; }\ntemplate <class T> struct S { static_assert(one(T{} < 1), "x"); static constexpr int v = 0; };\n',RUN,other=OTL)
P['wrong-effect-sizeof']=prog(reg('<').replace('constexpr bool operator<(other::W, T) {','constexpr auto operator<(other::W, T) {'),'template <class T> struct S { static_assert(sizeof(T{} < 1) == 1, "x"); static constexpr int v = 0; };\n',RUN,other=OTL)
P['same-callee']=prog('namespace legacy { constexpr bool operator<(other::W, int) { return true; } inline int get() { return 7; } }\n',SA,RUN,other=OTL)
P['fails-after']=prog('namespace legacy { constexpr bool operator<(other::W, int) { return false; } inline int get() { return 7; } }\n',SA,RUN,other=OTL)
P['right-pointer-twice']=prog(OPS,PI,'int main() { return acme::Pair<int *, 2>{23}.bits() + acme::Pair<char *, 1, int>{7}.bits() - 7 + legacy::K().k; }\n')
P['right-sizer-twice']=prog(OPS,SS,'int main() { return acme::len("abcdef") + acme::len("ab") + legacy::K().k; }\n')
# two assertions with the same text; the second also after a hider
P['right-same-text']=prog(OPS,'template <class T> struct S { static_assert(T{} < 1, "x"); static_assert(T{} < 1, "x"); static constexpr int v = 7; };\n','int main() { return acme::S<int>::v + legacy::K().k; }\n')
P['right-two-texts']=prog(OPS,'template <class T> struct S { static_assert(T{} < 1, "x"); static_assert(T{} < 2, "x"); static_assert(T{} <= 2, "y"); static constexpr int v = 7; };\n','int main() { return acme::S<int>::v + legacy::K().k; }\n')
P['right-nested']=prog(OPS,'template <class T> struct S { struct In { static_assert(T{} < 1, "x"); template <class U> struct D { static_assert(U{} < T{1}, "z"); static constexpr int v = 7; }; }; };\n','int main() { return acme::S<int>::In::D<int>::v + legacy::K().k; }\n')
P['right-partial']=prog(OPS,'template <class T, int N> struct S; template <class T> struct S<T, 1> { static_assert(T{} < 1, "x"); static constexpr int v = 7; };\n','int main() { return acme::S<int, 1>::v + legacy::K().k; }\n')
# the condition names what moves
P['names-mover']=prog(OPS+'namespace legacy { template <class T> constexpr bool fits(T a) { return a < 1; } }\n','','int main() { return S<int>::v + legacy::K().k; }\n')
P['names-mover']['files']['own.h']+='namespace legacy { template <class T> struct S { static_assert(fits(T{}), "x"); static_assert(K{} == K{}, "x"); static constexpr int v = 7; }; }\n'
P['names-mover']['files']['m.cpp']=P['names-mover']['files']['m.cpp'].replace('S<int>','legacy::S<int>')
FD='template <bool> struct F { static constexpr int v = 0; };\n'
P['friend-type']=prog(OPS,FD+'template <class T> struct S { friend struct F<(sizeof(T{} < 1) > 0)>; static constexpr int v = 7; };\n','int main() { return acme::S<int>::v + legacy::K().k; }\n')
# one of two assertions is wrong
P['wrong-one-of-two']=prog(reg('<'),'template <class T> struct S { static_assert(sizeof(T) < 100, "y"); static_assert(T{} < 1, "x"); static constexpr int v = 0; };\n',RUN,other=OTL)
for n in ('wrong-effect','wrong-effect-pick','wrong-effect-sizeof','same-callee','fails-after'):
    f=dict(P[n]['files']); f['m.cpp']='#include "own.h"\nint main() { return legacy::get(); }\n'; P['right-defonly-'+n]=dict(files=f,std=P[n]['std'])
if __name__=='__main__':
    names=[n for n in P if not os.environ.get('NAMES') or re.search(os.environ['NAMES'],n)]
    stds=os.environ.get('STDS','17,20,23').split(',')
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in names for s in stds if s>=P[n]['std']]
    with ThreadPoolExecutor(4) as ex:
        for o in ex.map(go,J): print(o,flush=True)
