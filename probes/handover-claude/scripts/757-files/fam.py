# fam.py <names|all> [modes] [stds]: the three families + the hasa form; SLIP=binary, POL=policy, SHOW=1 prints patches
import sys,os
from run import *
import t_j,t_n
A=sys.argv; sys.argv=['x']
exec(open('t_h2.py').read().split("for n in Q")[0])
F={'Jenum':(t_j.P['enum'],t_j.DN),'Jspec':(t_j.P['spec'],t_j.DN)}
_o=t_n.run
def cap(n,src,DEP_,**k): F[n]=(src,DEP_)
t_n.run=cap; src=open('t_n.py').read().split("if __name__=='__main__':")[1]
import textwrap
exec(textwrap.dedent(src),{**t_n.__dict__,'go':lambda n,s:F.__setitem__(n,(s,t_n.DEP))})
F.update({'h1':Q['h1'],'h2':Q['h2'],'h3':Q['h3']})
if __name__=='__main__':
    ns=F if A[1:2] in ([],['all']) else A[1].split(',')
    ms=A[2].split(',') if len(A)>2 else ['engine','ladders']
    st=tuple(A[3].split(',')) if len(A)>3 else ('c++20',)
    for n in ns: run(os.environ.get('TAG','F')+'-'+n,*F[n],policy=os.environ.get('POL','').replace(';','\n')+'\n',stds=st,modes=ms,show=st if os.environ.get('SHOW') else ())
