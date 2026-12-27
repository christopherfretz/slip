"""recs.py [dir...]: in the hand image of each kept run, the written-reference rows (front end's own dump) with exactly ONE of
their two ends in a read-only file; `new` = not present before the move in the same places."""
import sys,glob,os,re,subprocess,json
K='$BUILD/764-scratch/kiln-pin'; W='$BUILD/760-scratch'
def rows(d,f,fl):
    r=subprocess.run([K,*fl,'-w','-I'+d,'-fsyntax-only','-fkiln-dump-written-refs',f],capture_output=True,text=True); return r.stdout+r.stderr
if __name__=='__main__':
    d=sys.argv[1]; print(rows(d+'/hand',d+'/hand/'+(sys.argv[2] if len(sys.argv)>2 else 'm.cpp'),['-std=c++20'])[:6000])
def cross(d,units,fl):
    dep={'d.h','e.h'}|{os.path.basename(x) for x in glob.glob(d+'/dep/**',recursive=True)}; out=set()
    for u in units:
        for l in rows(d,f'{d}/{u}',fl).splitlines():
            m=re.match(r"(?:(\S+?):)?(\d+):(\d+)-\S+\s+(\S+)\s+'([^']*)' -> (\S+?)@(?:([^:@ ]+):)?(\d+):(\d+)",l)
            if m and m[4] in('redecl','elaborated','spec-target'):
                a=m[1] or u; b=m[7] or u
                if (os.path.basename(a) in dep)!=(os.path.basename(b) in dep): out.add(f"{m[4]} '{m[5]}' at {os.path.basename(a)}:{m[2]} -> {m[6]} at {os.path.basename(b)}:{m[8]}")
    return out
