# builds each published image with g++-13 and runs it; expects the source's 3
import glob,os,subprocess,shutil,concurrent.futures as cf,collections,sys
def one(d):
    if not os.path.exists(d+'/p') or not os.path.getsize(d+'/p'): return d,'nothing'
    shutil.rmtree(d+'/post',ignore_errors=True); shutil.copytree(d+'/s',d+'/post')
    subprocess.run(['patch','-p0','-s','-d',d+'/post','-i',d+'/p'],check=True)
    std=[s for s in('c++20','c++23') if s in os.path.basename(d)][0]; v=[]
    for t in('s','post'):
        b=subprocess.run(['g++-13','-std='+std,d+'/'+t+'/a.cpp','-o',d+'/x'],capture_output=True)
        v.append(subprocess.run([d+'/x']).returncode if b.returncode==0 else 'refused')
    return d,('acme' in open(d+'/post/a.cpp').read(),*v)
with cf.ThreadPoolExecutor(4) as ex: R=list(ex.map(one,sorted(glob.glob('$BUILD/scratch/hdr/wCall/*'))))
print(collections.Counter(r for _,r in R)); print([os.path.basename(d) for d,r in R if r!=(True,3,3)])
