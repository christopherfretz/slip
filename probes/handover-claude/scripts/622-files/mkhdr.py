"""One unit per libstdc++ header, version and standard -> $BUILD/622-scratch/hdr/compile_commands.json"""
import os,json,glob
S='$BUILD/622-scratch/hdr/'; J=[]
for v in ('13','14'):
    R=f'/usr/include/c++/{v}/'
    H=[f for f in os.listdir(R) if os.path.isfile(R+f)]
    for sub in ('ext','experimental','tr1','tr2','decimal','debug','parallel'): 
        H+=[sub+'/'+f for f in os.listdir(R+sub) if os.path.isfile(R+sub+'/'+f) and not f.endswith(('.tcc','_impl.h','.h'))] if os.path.isdir(R+sub) else []
    H.append('cxxabi.h') if 'cxxabi.h' not in H else None
    for std in ('20','23'):
        for h in sorted(set(H)):
            n=f'{v}-{std}-'+h.replace('/','_').replace('.','_')+'.cpp'
            open(S+n,'w').write(f'#include <{h}>\n')
            J.append(dict(directory=S,file=S+n,arguments=['clang++-19','-std=c++'+std,'-nostdinc++','-isystem',R,'-isystem',f'/usr/include/x86_64-linux-gnu/c++/{v}','-isystem',R+'backward','-c',S+n]))
json.dump(J,open(S+'compile_commands.json','w')); print(len(J))
