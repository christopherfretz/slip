import re,sys
log=sys.argv[1]; mode=sys.argv[2] if len(sys.argv)>2 else 'r13_off=true net=on'
side_hdr=None
for line in open(log):
    if line.startswith('-- ') and 'tables=true' in line and ('r13_off=true' in line)==('r13_off=true' in mode):
        print(line.rstrip()); side_hdr=True; continue
    if line.startswith('-- '): side_hdr=False; continue
    if side_hdr and line.startswith('   ') and 'VERDICT' not in line and 'counter' not in line:
        print(line.rstrip()); continue
    if 'VERDICT' in line and mode in line and '=> equal' not in line:
        print(line.rstrip())
