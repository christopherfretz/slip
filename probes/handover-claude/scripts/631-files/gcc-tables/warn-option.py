import subprocess
K='$BUILD/target/kilnpp/release/kiln'
D='int run() { return 7; }\nextern const int v;\nstatic const int m = v + 1;\n%s\nextern const int v = 4;\nint k = __builtin_constant_p(m) ? 6 : run();\n'
for n,h in {'none':'','m + 1':'int h() { return m + 1; }','return m':'int h() { return m; }','sizeof(m)':'int h() { return sizeof(m); }','int z = m;':'int z = m;'}.items():
    open('v.cpp','w').write(D%h); open('w.cpp','w').write(D%h+'int main(){ return k; }\n'); row=[]
    for fl in ([],['-w'],['-Wall','-Wextra']):
        f=[l.split('static-init=')[1].split()[0] for l in subprocess.run([K,'-std=c++17',*fl,'-fdump-ast','-fkiln-static-init-facts','v.cpp'],capture_output=True,text=True).stdout.splitlines() if ' k ' in l]
        r=[]
        for c in('g++-13','g++-14','clang++-19'):
            subprocess.run([c,'-std=c++17',*fl,'w.cpp','-o','w'],stderr=subprocess.DEVNULL); r.append(str(subprocess.run(['./w']).returncode))
        row.append(f"{' '.join(fl) or 'no flag'}: {f[0]} {'/'.join(r)}")
    print(f'{n:12}',' | '.join(row))
