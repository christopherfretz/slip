import sys,glob,os,json,re
sys.argv=['x','/nonexistent']; import importlib.util as I
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'recs.py')).read().replace("if __name__=='__main__':","if 0:"); exec(src)
for t in('ta','ta2'):
    for d in sorted(glob.glob(f'{W}/{t}/*-20-main-engine')):
        if not os.path.isdir(d+'/hand'): continue
        db=json.load(open(d+'/db.json')); us=[os.path.relpath(e['file'],d+'/src') for e in db]
        fl=[x.replace(d+'/src',d+'/hand') for x in db[0]['arguments'][1:] if not x.endswith('.cpp') and x not in('-c',)]
        a=cross(d+'/src',us,fl); b=cross(d+'/hand',us,fl); print(f"{os.path.basename(d)[:-15]:50}",'; '.join(sorted(b-a)) or '-',(' | also before: %d'%len(a&b) if a&b else ''))
