# the sources of the WP-584 tests that turn on merge B (nothing published): their values
import subprocess,glob,sys
for w in sys.argv[1:]:
    o={}
    for cc in('clang++-19','clang++-22','g++-13','g++-14'):
        for O in('-O0','-O2'):
            s=w+'/src'; t=sorted(glob.glob(s+'/*.cpp')); e='$BUILD/622-scratch/v584'
            r=subprocess.run([cc,'-std=c++23',O,'-w','-I'+s,'-o',e]+t,capture_output=True,text=True)
            o[cc+O]=subprocess.run([e]).returncode if r.returncode==0 else 'NO '+[l for l in r.stderr.splitlines() if 'error' in l or 'undefined' in l][0][:90]
    print(w.split('wp272-')[1],o if len(set(o.values()))>1 else 'all '+str(o['g++-13-O0']))
