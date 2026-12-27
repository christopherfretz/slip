"""own.py BIN RUNDIR: the hand images of img.py, verified with the plan and the first judgment's declaration of a real run of BIN."""
import os,sys,json,glob,shutil,subprocess as sp
B,R=sys.argv[1:3]; W="$BUILD/hdr-scratch/dir/img"; X="$BUILD/hdr-scratch/dir/imgv"; shutil.rmtree(X,ignore_errors=True)
env=dict(os.environ,SLIP_HARNESS="1"); plan=[p for p in glob.glob(R+"/st/plans/*") if os.path.isfile(p)]; decl=sorted(glob.glob(R+"/st/declared/*"),key=os.path.getmtime)
print("plans",len(plan),"declarations",len(decl))
V=X+"/st"; r=sp.run([B,"parse","--db",R+"/cdb.json","--store",V,"-j","1","--owned",R+"/own","--readonly",R+"/dep"],cwd=R,env=env,capture_output=True,text=True); P=[l.split()[-1] for l in r.stdout.splitlines() if l.startswith("plan")][0]; print("same plan",os.path.basename(plan[0]).startswith(P[:20]))
for n in("pre","as_written","A_two_directives","A2_two_rooted","B_old_only","C_old_only_and_pair","D_neu_only","E_two_and_pair"):
    d=X+"/"+n; os.makedirs(d+"/own"); os.makedirs(d+"/dep"); s=f"{W}/{n}"
    for a,b in(("dep/dep.h","dep/dep.h"),("info.h","own/info.h"),("m.cpp","own/m.cpp")): shutil.copy(s+"/"+a,d+"/"+b)
    for i,k in enumerate(decl):
        r=sp.run([B,"verify","--plan",P,"--store",V,"--round","1","--declared",k,"--root",R,"--post",d,"--findings","50","--locate","50","--report",d+f"/rep{i}"],cwd=R,env=env,capture_output=True,text=True)
        q=json.load(open(d+f"/rep{i}")) if os.path.exists(d+f"/rep{i}") else {}
        ms=[x["state"]+": "+x["message"][:110] for x in q.get("not_verified",[])]; gs=[(g.get("kind"),str(g.get("name") or g.get("names"))[:80]) for g in q.get("findings",{}).get("groups",[])] if q else []; fs=0 and sorted({(x.get("kind") or x.get("class"),str(x.get("name") or x.get("names"))[:70]) for x in q.get("findings",[]) if isinstance(x,dict)})
        print(f"{n:20} decl{i} {q.get('verdict')} rc {r.returncode} {ms} {gs} {'' if q else r.stderr[-200:]}")
