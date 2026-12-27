# mksum2.py: `sides` of the closure's FIRST plan for the comparison of the second image: movers = the llvm:: entities of the unit list less the plan's 10 stayers
import json,sys
U,OUT=sys.argv[1:3]
W='$BUILD/755-scratch/'; ENT={'function','function_template','class','class_template','partial_specialisation','enumeration','variable','variable_template','alias','alias_template'}
T=set()
for l in open(W+'r13/755-C-closure-gnu23-w22-p/store/stay-explain.1'):
    f=l.rstrip('\n').split('\t')
    if f[0] in('S1','S1g','S2','S3','S4','S5','S6','S7','S8'): T.add(next(x for x in f if len(x)==64)); print([x[:60] for x in f])
M=set()
for l in open(U,errors='replace'):
    f=l.rstrip('\n').split('\t')
    if len(f)==8 and f[2]!='enumerator' and f[3]=='declared' and f[5].startswith('llvm::') and f[0] not in T: M.add(f[0])
print('movers',len(M),'stayers',len(T))
json.dump({'from':'llvm','to':'mason','stop_reason':'not published','sides':{'movers':sorted(M),'stayers':sorted(T)}},open(OUT,'w'))
