"""opr2.py: as opr.py, but both images already name the signature of what the operand selects after the move"""
import sys,os
sys.argv=[sys.argv[0],*sys.argv[1:]]
import opr,g
from g import prog,ThreadPoolExecutor,go
from opr import P,OPS,OPS2,PRE,OT,F
P.clear(); g.R='$BUILD/hdr-scratch/g730/wopr2'
CH=OPS.replace("char make(Tag, T) { return","char make(int, T) { return")
assert CH!=OPS
SIG=CH.replace("inline int get()","using Sig = decltype(make(1, 1)); static_assert(sizeof(Sig) == 1);\ninline int get()")
EV='template <class T> struct S { static_assert(T{} < 1 && Arr<char, make(1, 1)>::ok, "x"); static constexpr int v = 0; };\n'
RUN='int main() { return acme::S<int>::v + legacy::get(); }\n'
P['wrong-sig-value']=prog(SIG,PRE+EV,RUN,other=OT)
P['wrong-sig-type']=prog(SIG,PRE+F['type'].replace('sizeof(decltype(make(1, 1))) == 1','noexcept(Arr<char, make(1, 1)>::ok)'),RUN,other=OT)
# plain functions: nothing is instantiated, so nothing changes
PL=OPS[:OPS.index('inline int count')]+'constexpr char make(int, int) { return 1; }\ninline int get() { return 5; }\n}\n'
P['right-plain']=prog(PL,PRE.replace('template <class T> constexpr char make(T, long)','constexpr char make(int, long)')+F['value'],RUN,other=OT)
if __name__=='__main__':
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in P for s in ('17','20','23')]
    with ThreadPoolExecutor(4) as ex:
        for o in ex.map(go,J): print(o,flush=True)
