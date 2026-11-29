# Reviewer harness: a fake workspace + fake cargo driving the real xtask binary's
# `ci --step test|kiln` path. Packages and targets are described in Python.
import json, os, subprocess, stat, time, shutil
XTASK = '/build/slip-helper/target-rev-206c/debug/xtask'
BASE = '/build/slip-helper/zz-206c/fake'
FAKE_CARGO = r'''#!/bin/sh
[ "$1" = --probe ] && exit 0
echo "$*" >> "$W/cargo.log"
if [ "$1" = metadata ]; then
  [ -f "$W/meta.fail" ] && { echo "meta failing on purpose" >&2; exit 3; }
  [ -f "$W/meta.sleep" ] && sleep $(cat "$W/meta.sleep")
  cat "$W/meta.json"; exit 0
fi
if [ "$1" = test ] && [ "$2" = --no-run ]; then
  [ -f "$W/build.sleep" ] && { echo $$ > "$W/build.pid"; sleep $(cat "$W/build.sleep"); }
  case " $* " in *" -p slip_kiln "*) cat "$W/kiln.jsonl" ;; *) cat "$W/test.jsonl" ;; esac
  [ -f "$W/build.rc" ] && exit $(cat "$W/build.rc")
  exit 0
fi
if [ "$1" = test ] && [ "$2" = --doc ]; then
  [ -f "$W/doc.sleep" ] && { echo $$ > "$W/doc.pid"; sleep $(cat "$W/doc.sleep"); }
  exit 0
fi
exit 0
'''
def wr(path, text, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f: f.write(text)
    if mode: os.chmod(path, mode)
class WS:
    def __init__(self, tag):
        self.w = f'{BASE}/{tag}'
        if os.path.exists(self.w): shutil.rmtree(self.w)
        os.makedirs(self.w + '/target'); os.makedirs(self.w + '/markers'); os.makedirs(self.w + '/testroot')
        os.makedirs(self.w + '/cargo_home')
        wr(self.w + '/bin/cargo', FAKE_CARGO, 0o755)
        self.pkgs = {}   # name -> list of (tname, kind, test_flag, body or None)
        self.default = []
        self.extra_lines = {'test': [], 'kiln': []}
        self.build_env = {}
        self.features = {}
    def pkg_id(self, name): return f'path+file://{self.w}/crates/{name}#0.0.0'
    def target(self, pkg, tname, body='echo ok', kind='test', test=True, built=True, step='test', exe_name=None, rf=None):
        self.pkgs.setdefault(pkg, []).append(dict(tname=tname, kind=kind, test=test, body=body, built=built, step=step, exe_name=exe_name, rf=rf))
    def src(self, pkg, t):
        return f"{self.w}/crates/{pkg}/{'src/lib.rs' if t['kind']=='lib' else 'tests/'+t['tname']+'.rs'}"
    def finish(self, default=('fake_default',), mutate=None):
        lines = {'test': [], 'kiln': []}
        packages = []
        for pkg, ts in self.pkgs.items():
            pid = self.pkg_id(pkg); man = f'{self.w}/crates/{pkg}/Cargo.toml'
            os.makedirs(os.path.dirname(man), exist_ok=True)
            targets = []
            for t in ts:
                td = dict(name=t['tname'], kind=[t['kind']], src_path=self.src(pkg, t), test=t['test'])
                if t.get('rf') is not None: td['required-features'] = t['rf']
                targets.append(td)
                if t['built']:
                    exe = f"{self.w}/bins/{pkg}/{t['exe_name'] or t['tname']}"
                    if t['body'] is not None:
                        wr(exe, '#!/bin/sh\n[ "$1" = --probe ] && exit 0\n' + f': > "{self.w}/markers/{pkg}.{t["tname"]}"\n' + t['body'] + '\n', 0o755)
                    lines[t['step']].append(json.dumps(dict(reason='compiler-artifact', package_id=pid, manifest_path=man,
                        target=dict(kind=[t['kind']], name=t['tname'], src_path=self.src(pkg, t)), profile=dict(test=True), executable=exe)))
            if pkg in self.build_env:
                lines['kiln' if pkg in KILN else 'test'].insert(0, json.dumps(dict(reason='build-script-executed', package_id=pid, env=self.build_env[pkg], out_dir=self.w+'/out')))
            pd = dict(id=pid, name=pkg, version='0.0.0', manifest_path=man, authors=[], targets=targets)
            if pkg in self.features: pd['features'] = self.features[pkg]
            packages.append(pd)
        for k in KILN:
            if k not in self.pkgs:
                packages.append(dict(id=self.pkg_id(k), name=k, version='0.0.0', manifest_path=f'{self.w}/crates/{k}/Cargo.toml', authors=[], targets=[]))
        meta = dict(target_directory=self.w + '/target', workspace_default_members=[self.pkg_id(d) for d in default], packages=packages)
        for s in ('test', 'kiln'):
            lines[s] += self.extra_lines[s]
            lines[s].append(json.dumps(dict(reason='build-finished', success=True)))
        self.meta, self.lines = meta, lines
        if mutate: mutate(self)
        wr(self.w + '/meta.json', self.meta if isinstance(self.meta, str) else json.dumps(self.meta))
        for s in ('test', 'kiln'):
            v = self.lines[s]
            wr(self.w + f'/{s}.jsonl', v if isinstance(v, str) else '\n'.join(v) + '\n')
    def env(self, extra=None):
        e = {k: v for k, v in os.environ.items() if not (k.startswith('CARGO_TARGET_') and k.endswith('_RUNNER'))}
        for k in ('MAKEFLAGS', 'SLIP_CI_JOBS', 'SLIP_TEST_RSS_CAP_KB'): e.pop(k, None)
        e.update(CARGO=self.w + '/bin/cargo', CARGO_HOME=self.w + '/cargo_home', CARGO_TARGET_DIR=self.w + '/target',
                 SLIP_TEST_ROOT=self.w + '/testroot', W=self.w, CARGO_MANIFEST_DIR=self.w + '/xtask')
        if extra: e.update(extra)
        return e
    def run(self, step='test', extra=None, timeout=120):
        r = subprocess.run([XTASK, 'ci', '--step', step], cwd=self.w, env=self.env(extra), capture_output=True, timeout=timeout)
        return r.returncode, r.stdout.decode('utf-8', 'replace'), r.stderr.decode('utf-8', 'replace')
    def popen(self, step='test', extra=None):
        return subprocess.Popen([XTASK, 'ci', '--step', step], cwd=self.w, env=self.env(extra), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    def ran(self):
        return sorted(os.listdir(self.w + '/markers'))
    def leftovers(self):
        out = []
        for d, _, fs in os.walk(self.w + '/testroot'):
            out += [os.path.join(d, x) for x in fs]
            if d != self.w + '/testroot': out.append(d)
        return out
KILN = ['slip_kiln', 'slip_digest', 'slip_script', 'slip_refactor', 'slip_cli']
def mkfifo(path, n):
    if os.path.exists(path): os.unlink(path)
    os.mkfifo(path)
    fd = os.open(path, os.O_RDWR)
    os.write(fd, b'+' * n) if n else None
    return fd
def fifo_count(fd):
    # Count bytes without consuming: read all non-blocking then write back.
    import fcntl
    fl = fcntl.fcntl(fd, fcntl.F_GETFL); fcntl.fcntl(fd, fcntl.F_SETFL, fl | os.O_NONBLOCK)
    data = b''
    try:
        while True:
            c = os.read(fd, 4096)
            if not c: break
            data += c
    except BlockingIOError: pass
    fcntl.fcntl(fd, fcntl.F_SETFL, fl)
    if data: os.write(fd, data)
    return len(data)
def alive(pid):
    try:
        st = open(f'/proc/{pid}/stat').read()
        return st.rsplit(')', 1)[1].split()[0] != 'Z'
    except FileNotFoundError: return False
