# Every top-level header alone, with the plugin members.cpp. Writes members.tsv.
import os,subprocess,collections,json,pathlib
from concurrent.futures import ThreadPoolExecutor
D=os.path.dirname(os.path.abspath(__file__))
def H(V): p=pathlib.Path(f'/usr/include/c++/{V}'); return [q.name for q in sorted(p.iterdir()) if q.is_file() and ('.' not in q.name or q.name.endswith('.h'))]
def one(j):
    V,s,h=j; c=subprocess.run(['clang++-19','-x','c++',f'-std=c++{s}',f'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/{V}','-w','-fsyntax-only',f'-fplugin={D}/members.so','-Xclang','-plugin','-Xclang','members','-'],input=f'#include <{h}>\nint main(){{}}\n',capture_output=True,text=True)
    return c.returncode,[l.split('\t')[1:] for l in c.stdout.splitlines() if l.startswith('MEMBER')]
jobs=[(V,s,h) for V in('13','14') for s in('17','20','23') for h in H(V)]
with ThreadPoolExecutor(6) as ex: R=dict(zip(jobs,ex.map(one,jobs)))
with open(D+'/members.tsv','w') as f:
    f.write('libstdcxx\tstandard\theader\tmember\tfile\thas_definition\tdefinition_instantiated\tcall_fp_behind_a_name\tthrough_all_names\tspecialization\n')
    for (V,s,h),(rc,L) in R.items():
        for m in (L if not rc else [['','DOES NOT COMPILE','','','','','']]): m[1]=m[1].split('/')[-1]; f.write('\t'.join([V,'C++'+s,h]+m)+'\n')
