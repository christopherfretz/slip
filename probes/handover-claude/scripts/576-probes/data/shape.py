import gzip,json,sys
def sk(v,d=0,m=4):
    p='  '*d
    if isinstance(v,dict):
        for i,(k,x) in enumerate(v.items()):
            if i>45: print(p+'...',len(v)); break
            if isinstance(x,(dict,list)) and x:
                print(p+f'{k}: {type(x).__name__}[{len(x)}]')
                if d<m: sk(x,d+1,m)
            else: print(p+f'{k} = {str(x)[:90]}')
    elif isinstance(v,list) and v:
        sk(v[0],d,m) if isinstance(v[0],(dict,list)) else print(p+str(v[:4])[:200])
for f in sys.argv[2:]:
    print('#####',f); sk(json.load(gzip.open(f)),0,int(sys.argv[1]))
