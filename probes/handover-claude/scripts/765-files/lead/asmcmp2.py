import sys,re,difflib
def norm(p,src):
    t=open(p,errors='replace').read().replace('$BUILD/755-scratch/cmpclos/image2/','$BUILD/corpus13gp/llvm/')
    if src: t=re.sub(r'\bllvm::','mason::',t.replace('4llvm','5mason'))
    return t.split('\n')
a,b=norm(sys.argv[1],1),norm(sys.argv[2],0)
d=[l for l in difflib.unified_diff(a,b,lineterm='',n=0) if not l.startswith(('---','+++','@@'))]
print(len(a),len(b),'differing lines',len(d)); 
for l in d[:int(sys.argv[3])]: print('  ',l[:330])
