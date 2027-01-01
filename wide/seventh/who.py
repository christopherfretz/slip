#!/usr/bin/env python3
"""Which worker process published which result of a run, in order.

    who.py STORE OUT.tsv PID_FILE

A worker writes its result as STORE/tmp/<process>.<token>.<n>.tmp and renames it to shards/<plan>/<phase>.<round>/<reader>.shard
(crates/slip_exec/src/store.rs). The run records do not name the process, so this looks on from outside with inotify, which
changes nothing for the run: one line for each rename, with the time, the process, its token, the step's directory and the reader.
Ends when the process in PID_FILE has ended.
"""
import ctypes
import os
import select
import struct
import sys
import time

store, out, pid_file = sys.argv[1:]
MOVED_FROM, MOVED_TO, CREATE, ISDIR, OVERFLOW, ONLYDIR = 0x40, 0x80, 0x100, 0x40000000, 0x4000, 0x01000000
libc = ctypes.CDLL(None, use_errno=True)
fd = libc.inotify_init1(os.O_NONBLOCK)
where = {}


def watch(d):
    w = libc.inotify_add_watch(fd, os.fsencode(d), MOVED_FROM | MOVED_TO | CREATE | ONLYDIR)
    if w < 0:
        return
    if w not in where:
        where[w] = d
        if d != store + '/tmp':
            for e in os.scandir(d):
                if e.is_dir():
                    watch(e.path)


f = open(out, 'w', buffering=1)
f.write('unix_time\tprocess\ttoken\tstep\treader\n')
while not os.path.isdir(store + '/tmp') or not os.path.isdir(store + '/shards'):
    time.sleep(0.2)
watch(store + '/tmp')
watch(store + '/shards')
source, quiet, began = {}, 0, time.time()
while True:
    if not select.select([fd], [], [], 5)[0]:
        try:
            os.kill(int(open(pid_file).read()), 0)
            quiet = 0
        except FileNotFoundError:
            if time.time() - began > 900:
                break
        except OSError:
            quiet += 1
            if quiet > 3:
                break
        continue
    data, at = os.read(fd, 1 << 16), 0
    while at < len(data):
        w, mask, cookie, n = struct.unpack_from('iIII', data, at)
        name = os.fsdecode(data[at + 16:at + 16 + n].rstrip(b'\0'))
        at += 16 + n
        d = where.get(w, '')
        if mask & OVERFLOW:
            f.write('# events were lost at %.3f\n' % time.time())
        elif mask & CREATE and mask & ISDIR and d != store + '/tmp':
            watch(d + '/' + name)
        elif mask & MOVED_FROM and d == store + '/tmp':
            source[cookie] = name
        elif mask & MOVED_TO and name.endswith('.shard'):
            s = source.pop(cookie, '?.?').split('.')
            f.write('%.3f\t%s\t%s\t%s\t%s\n' % (time.time(), s[0], s[1], d.split('/shards/')[-1], name[:-6]))
        if len(source) > 10000:
            source.clear()
