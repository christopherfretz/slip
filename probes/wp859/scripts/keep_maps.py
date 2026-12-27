"""keep_maps.py OUT : hard-links the map shards of every plan to OUT/maps (the tool may delete old ones), until OUT/rc exists."""
import os, sys, time
out = sys.argv[1]; shards = out + '/store/shards'
while True:
    done = os.path.exists(out + '/rc')
    for plan in os.listdir(shards) if os.path.isdir(shards) else []:
        for d in os.listdir(f'{shards}/{plan}'):
            if not d.startswith('map.'): continue
            to = f'{out}/maps/{d}'; os.makedirs(to, exist_ok=True)
            try: names = os.listdir(f'{shards}/{plan}/{d}')
            except OSError: continue
            for f in names:
                src, dst = f'{shards}/{plan}/{d}/{f}', f'{to}/{f}'
                if '.tmp' in f or not os.path.isfile(src): continue
                try:
                    if os.path.exists(dst):
                        if os.path.samefile(src, dst): continue
                        os.replace(dst, dst + '@old')
                    os.link(src, dst)
                except OSError: pass
    if done: break
    time.sleep(10)
