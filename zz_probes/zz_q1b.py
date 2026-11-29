import sys, json, os
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_fake import WS, wr
from zz_q1_mf3_lib import case, base
CR = {'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER': '/Volumes/AgentWork/slip-helper/scripts/capped-run.sh', 'SLIP_TEST_RSS_CAP_KB': '6291456'}
case('W3b-killed-after-last-test-under-capped-run', lambda w: w.target('fake_default', 'dies', "echo 'test result: ok. 1 passed'; kill -KILL $$"), extra=CR)
case('W3c-segv-under-capped-run', lambda w: w.target('fake_default', 'segv', "kill -SEGV $$"), extra=CR)
case('W3d-exit-137-no-signal-under-capped-run', lambda w: w.target('fake_default', 'x137', "exit 137"), extra=CR)
case('W3e-rss-kill-under-capped-run', lambda w: w.target('fake_default', 'hog', "exec python3 -c 'import time; x = bytearray(300*1024*1024); time.sleep(5)'"),
     extra=dict(CR, SLIP_TEST_RSS_CAP_KB='65536'))
case('W3f-SLIP_TEST_RSS_CAP_KB=0-envsh-off-switch', lambda w: w.target('fake_default', 'a'), expect='PASS', extra={'SLIP_TEST_RSS_CAP_KB': '0'})

from zz_q1_mf3_lib import show
for tag, blob in [('F15-invalid-utf8-line-in-stream', b'{"reason":"compiler-message","rendered":"\xff\xfe"}\n'),
                  ('F15b-raw-garbage-bytes', b'\xff\xfe\x00\n')]:
    ws = WS(tag); base(ws); ws.finish()
    with open(ws.w + '/test.jsonl', 'ab') as f: f.write(blob)
    rc, out, err = ws.run('test'); show(tag, rc, out, err, ws, 'FAIL')
