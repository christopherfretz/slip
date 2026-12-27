# CPU seconds (user+sys) of each touched test binary, best of 3; $1 = label. Run in the tree that is checked out.
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/597m RUST_TEST_THREADS=6; cd $BUILD/wt/597m
bash $BUILD/heavy.sh cargo test --no-run -p slip_script --test api --test effects --test header --test subject_entities --test subject_keys --test subject_references --test wire > $BUILD/target/597/cost-$1.log 2>&1 || { echo BUILD; exit 1; }
bash $BUILD/heavy.sh cargo test --no-run -p slip_cli --test identifier_obligation >> $BUILD/target/597/cost-$1.log 2>&1 || { echo BUILD; exit 1; }
cat > $BUILD/target/597/time-main.py <<'P'
import subprocess,resource,re,sys,os
log=open('$BUILD/target/597/cost-%s.log'%sys.argv[1]).read()
for name,b in re.findall(r'Executable tests/(\w+)\.rs \((\S+)\)',log):
    d='$BUILD/wt/597m/crates/'+('slip_cli' if name=='identifier_obligation' else 'slip_script'); best=[]
    for _ in range(3):
        a=resource.getrusage(resource.RUSAGE_CHILDREN)
        r=subprocess.run([b],cwd=d,capture_output=True,text=True)
        z=resource.getrusage(resource.RUSAGE_CHILDREN)
        best.append(z.ru_utime+z.ru_stime-a.ru_utime-a.ru_stime)
    print(sys.argv[1],name,'%.2f'%min(best),'rc',r.returncode,flush=True)
P
python3 $BUILD/target/597/time-main.py $1
