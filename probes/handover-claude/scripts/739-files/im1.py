# im1.py <run dir> <pass>: write the image of a judge pass beside the run, compile it with two compilers
import json,subprocess,sys,os,shutil
d,n=sys.argv[1],int(sys.argv[2]); std=sys.argv[3]; B='$BUILD/739-scratch/slip-739x477'
p=json.load(open(d+'/q'))['judge_passes'][n]; j=json.loads(subprocess.run([B,'dump',d+'/st/overlays/'+p['overlay']+'.ovly'],capture_output=True,text=True).stdout)['sections']['overlay']
s=os.path.dirname(d)+'/src'; g=f'{d}/im{n}'; shutil.rmtree(g,ignore_errors=True); shutil.copytree(s,g)
for f in j['files']:
  if f.get('post') and f['post'].get('content'): shutil.copy(d+'/st/blobs/'+f['post']['content'],f['path'].replace(s,g))
print(subprocess.run(['diff','-ru',s,g],capture_output=True,text=True).stdout)
C=sorted(x for x in os.listdir(g) if x.endswith('.cpp'))
for c in('clang++-19','g++-13','g++-14'):
  for t,w in((s,'before'),(g,'after')):
    r=subprocess.run([c,'-std='+std,'-I.','-w']+C+['-o','/tmp/im1x'],cwd=t,capture_output=True,text=True); print(c,w,'rc',r.returncode,'value',subprocess.run(['/tmp/im1x']).returncode if r.returncode==0 else '',[l for l in r.stderr.split('\n') if 'error:' in l][:2])
