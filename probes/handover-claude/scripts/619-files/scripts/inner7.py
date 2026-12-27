"""inner7.py: attempts at an incomplete route set (inc/inc2.py), with the value 7 -> 50 (wrong) or 7 (right)."""
import sys,re; sys.path.insert(0,'$BUILD/619-scratch/inc')
import inner,inc2
P={}
src=open('$BUILD/619-scratch/inc/inc.py').read() if False else None
for n,(dep,pre) in inc2.P.items():
    P[f'{n}-wrong']=(dep,pre); P[f'{n}-right']=(dep.replace('? 50 : 7','? 7 : 7'),pre)
for n in 'depbase depbase-this using-type using-gone fnusing incarg memfn-body nested friend concept-in lambda'.split():
    t=open(f'$BUILD/619-scratch/inc/{n}a.cpp').read(); i=t.index('namespace legacy { struct E'); dep,pre=t[:i],t[i:]
    P[f'x{n}-wrong']=(dep,pre); P[f'x{n}-right']=(dep.replace('? 50 : 7','? 7 : 7'),pre)
if __name__=='__main__': print(len(P))
