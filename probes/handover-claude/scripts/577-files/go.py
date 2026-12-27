import sys; sys.path.insert(0,'$NOTES/577-files')
import lib; from progs import P
from forms import F
for k,v in F.items(): v=dict(v); v.pop('_v'); P[k]=dict(v,min=20) if 'concept' in v['m.cpp'] else v
b=sys.argv[1]; names=sys.argv[2].split(',') if len(sys.argv)>2 and sys.argv[2]!='all' else list(P)
modes=sys.argv[3].split(',') if len(sys.argv)>3 else ('ord','lad'); stds=sys.argv[4].split(',') if len(sys.argv)>4 else ('17','20','23')
lib.run(b,{n:P[n] for n in names},modes,stds,show='show' in sys.argv)
