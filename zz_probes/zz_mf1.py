import sys, os, re
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_fake import WS, mkfifo, fifo_count
def run(tag, tokens, env, n=30):
    ws = WS(tag)
    act = ws.w + '/active'; pk = ws.w + '/peaks'; os.makedirs(act); os.makedirs(pk)
    for i in range(n):
        ws.target('fake_default', f'p{i:02d}', f': > "{act}/p{i}"; sleep 0.6; ls -1 "{act}" | wc -l > "{pk}/p{i}"; sleep 0.3; rm -f "{act}/p{i}"')
    ws.finish()
    extra = dict(env)
    fd = None
    if tokens is not None:
        fifo = ws.w + '/js.fifo'; fd = mkfifo(fifo, tokens); extra['MAKEFLAGS'] = f'-j --jobserver-auth=fifo:{fifo}'
    rc, out, err = ws.run('test', extra, timeout=300)
    hdr = next((l for l in out.splitlines() if 'running' in l and 'binar' in l), out.strip().splitlines()[-3:] )
    peaks = [int(open(f'{pk}/{f}').read()) for f in os.listdir(pk)]
    left = fifo_count(fd) if fd is not None else None
    print(f'[{tag}] rc={rc} tokens_in={tokens} tokens_after={left} peak_concurrent={max(peaks) if peaks else None} ran={len(peaks)}/{n}\n    {hdr}')
    if rc and not peaks: print('   ', out.strip().splitlines()[-3:])
run('C1-16tok-env-unset', 16, {})
run('C2-16tok-envsh-cap-6GiB', 16, {'SLIP_TEST_RSS_CAP_KB': '6291456'})
run('C3-16tok-jobs16-cap1GiB', 16, {'SLIP_CI_JOBS': '16', 'SLIP_TEST_RSS_CAP_KB': '1048576'})
run('C4-16tok-jobs32-cap512MiB', 16, {'SLIP_CI_JOBS': '32', 'SLIP_TEST_RSS_CAP_KB': '524288'})
run('C5-2tok-default', 2, {})
run('C6-0tok-default', 0, {}, n=6)
run('C6b-no-jobserver-jobs8', None, {'SLIP_CI_JOBS': '8', 'SLIP_TEST_RSS_CAP_KB': '1048576'})
run('C7a-jobs-whitespace', 16, {'SLIP_CI_JOBS': ' 3 '}, n=8)
for v in ['3abc', '-1', '99999999999999999999999', '']:
    run(f'C7b-jobs-{v!r}', 16, {'SLIP_CI_JOBS': v}, n=2)
run('C8-cap-huge', 16, {'SLIP_TEST_RSS_CAP_KB': str(1 << 60)}, n=6)
run('C8b-cap-empty', 16, {'SLIP_TEST_RSS_CAP_KB': ''}, n=2)
run('C9-mem-smaller-than-one-cap', 16, {'SLIP_TEST_RSS_CAP_KB': str(32 * 1024 * 1024)}, n=6)
