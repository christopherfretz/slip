"""the programs WP-609 pins for an indeterminate row, from its fixture texts (copied, with their //cause)"""
import pathlib
P={}; CAUSE={}
D=pathlib.Path('$BUILD/616-scratch/x/609')
for f in ('lost_indeterminate','wrong_indeterminate','indeterminate'):
    n=None
    for l in (D/(f+'.txt')).read_text().splitlines():
        if l.startswith('//== '):
            _,n,std,b,a=l.split(); P[n]=(('llvm::sys','llvm::msys'),{'STD':std,n+'.cpp':''}); CAUSE[n]=(f,b,a,'')
        elif n and l.startswith('//cause '): CAUSE[n]=CAUSE[n][:3]+(l[8:],)
        elif n and l.startswith('//'): P[n][1].setdefault('POLICY',''); 
        elif n: P[n][1][n+'.cpp']+=l+'\n'
for n in P:
    if P[n][1].get('POLICY')=='' : P[n][1].pop('POLICY')
