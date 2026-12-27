import os,subprocess,shutil
R='$BUILD/613-scratch/gccrun/w/'
for d in sorted(os.listdir(R)):
    w=R+d; m,std,n=d.split('-',2); os.chdir(w)
    pub=os.path.exists('p') and os.path.getsize('p')>0; o=[]
    if pub:
        shutil.rmtree('img',ignore_errors=True); shutil.copytree('src','img/src')
        subprocess.run(['patch','-s','-p0','-d','img/src','-i',w+'/p'],check=True)
    for root in ['src']+(['img/src'] if pub else []):
        for cc in ('clang++-19','g++-14'):
            r=subprocess.run([cc,'-w','-std='+std,'-Idep',root+'/m.cpp','-o','x'],capture_output=True,text=True)
            o.append(str(subprocess.run(['./x']).returncode) if r.returncode==0 else 'CE')
    print(f"{n:10} {std} {m} before clang {o[0]} g++ {o[1]} | "+(f"PUBLISHED clang {o[2]} g++ {o[3]}" if pub else 'not published'))
