#!/bin/bash
# Usage: fetch-gcc16.sh [dir]   (default $GCC16 of env.sh)
# Unpacks the official Docker Hub image library/gcc:16.1.0-trixie (linux/amd64) without Docker and adds the wrapper <dir>/g++-16.
# Safe to re-run: a finished directory (marker .image-digest) is left alone; layers already downloaded and verified are reused.
# Every manifest and layer is checked against its sha256. The image is untrusted: only regular files, directories and links whose
# target stays inside <dir> are unpacked; nothing from it is run here except the compiler in the proof at the end.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"; D=${1:-$GCC16}
IMAGE=sha256:cd2f00996416e8472910a09236c29bf4a3904929c1e862ef06fe2b76b809737c   # linux/amd64 manifest of gcc:16.1.0-trixie
DL=$D.layers
if [ "$(cat "$D/.image-digest" 2>/dev/null)" != "$IMAGE" ]; then
  if [ -d "$D" ] && [ -n "$(ls -A "$D")" ]; then echo "$D is not empty and not finished: remove it first" >&2; exit 1; fi
  mkdir -p "$D" "$DL"
  nice -n 10 python3 -I - "$D" "$DL" "$IMAGE" <<'PY'
import hashlib, json, os, shutil, sys, tarfile, urllib.request
root, dl, image = os.path.realpath(sys.argv[1]), sys.argv[2], sys.argv[3]
REG = 'https://registry-1.docker.io/v2/library/gcc'
tok = json.load(urllib.request.urlopen('https://auth.docker.io/token?service=registry.docker.io&scope=repository:library/gcc:pull', timeout=60))['token']
class NoAuthRedirect(urllib.request.HTTPRedirectHandler):   # the blob store refuses the registry's token
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.startswith('https://'): raise SystemExit('redirect away from https: ' + newurl)
        return urllib.request.Request(newurl)
opener = urllib.request.build_opener(NoAuthRedirect)
def get(path):
    return opener.open(urllib.request.Request(REG + path, headers={'Authorization': 'Bearer ' + tok,
        'Accept': 'application/vnd.oci.image.manifest.v1+json'}), timeout=120)
raw = get('/manifests/' + image).read()
if 'sha256:' + hashlib.sha256(raw).hexdigest() != image: raise SystemExit('manifest digest mismatch')
layers = json.loads(raw)['layers']
def inside(p): return p == root or p.startswith(root + os.sep)
def place(name):   # the path in root, with every existing parent resolved
    parts = [x for x in name.split('/') if x not in ('', '.')]
    if '..' in parts: raise SystemExit('refused member: ' + name)
    if not parts: return None
    parent = os.path.realpath(os.path.join(root, *parts[:-1]))
    if not inside(parent): raise SystemExit('refused parent: ' + name)
    return os.path.join(parent, parts[-1])
def drop(p):
    if os.path.islink(p) or os.path.isfile(p): os.unlink(p)
    elif os.path.isdir(p): shutil.rmtree(p)
skipped = 0
for i, l in enumerate(layers):
    hexd = l['digest'].split(':')[1]; f = os.path.join(dl, hexd)
    def ok():
        if not os.path.exists(f): return False
        h = hashlib.sha256()
        with open(f, 'rb') as s:
            for b in iter(lambda: s.read(1 << 20), b''): h.update(b)
        return h.hexdigest() == hexd
    if not ok():
        with get('/blobs/' + l['digest']) as r, open(f, 'wb') as o: shutil.copyfileobj(r, o, 1 << 20)
        if not ok(): raise SystemExit('layer digest mismatch: ' + l['digest'])
    print('layer', i + 1, 'of', len(layers), l['size'] >> 20, 'MiB, sha256 ok', flush=True)
    with tarfile.open(f, 'r:*') as t:
        for m in t:
            p = place(m.name)
            if p is None: continue
            base = os.path.basename(p)
            if base == '.wh..wh..opq':
                for x in os.listdir(os.path.dirname(p)): drop(os.path.join(os.path.dirname(p), x))
                continue
            if base.startswith('.wh.'): drop(os.path.join(os.path.dirname(p), base[4:])); continue
            if m.isdir():
                if os.path.islink(p) and os.path.isdir(os.path.realpath(p)) and inside(os.path.realpath(p)): continue
                if not os.path.isdir(p) or os.path.islink(p): drop(p); os.makedirs(p)
                continue
            os.makedirs(os.path.dirname(p), exist_ok=True)
            if m.isreg():
                drop(p)
                with t.extractfile(m) as s, open(p, 'xb') as o: shutil.copyfileobj(s, o, 1 << 20)
                os.chmod(p, 0o755 if m.mode & 0o111 else 0o644)
            elif m.issym():
                # an absolute target means the image's root: write it relative, inside root
                tgt = os.path.join(root, m.linkname.lstrip('/')) if m.linkname.startswith('/') else os.path.join(os.path.dirname(p), m.linkname)
                tgt = os.path.normpath(tgt)
                if not inside(tgt): skipped += 1; continue
                drop(p); os.symlink(os.path.relpath(tgt, os.path.dirname(p)), p)
            elif m.islnk():
                src = place(m.linkname)
                if src is None or os.path.islink(src) or not os.path.isfile(src): skipped += 1; continue
                if src != p: drop(p); os.link(src, p)
            else: skipped += 1   # devices, pipes
print('unpacked;', skipped, 'members left out (devices, links that lead out)')
PY
  printf '%s\n' "$IMAGE" > "$D/.image-digest"
  find "$DL" -mindepth 1 -delete; rmdir "$DL"
fi
cat > "$D/g++-16" <<W
#!/bin/sh
exec $D/usr/local/bin/g++ -Wl,-rpath,$D/usr/local/lib64 "\$@"
W
chmod 755 "$D/g++-16"
# proof: a reflection program is compiled, linked and run
P=$(mktemp -d); trap 'rm -f "$P/p.cpp" "$P/p"; rmdir "$P"' EXIT
cat > "$P/p.cpp" <<'C'
#include <meta>
#include <cstdio>
namespace a { struct T { int x; long y; }; }
template <std::meta::info R> struct Gen {
  static constexpr auto ctx = std::meta::access_context::unchecked();
  static constexpr int n = std::meta::nonstatic_data_members_of(R, ctx).size();
  typename [:R:] v{};
};
int main() { std::printf("%s %d\n", std::meta::identifier_of(^^a::T).data(), Gen<^^a::T>::n); return Gen<^^a::T>::n == 2 ? 0 : 1; }
C
"$D/g++-16" -std=c++26 -freflection "$P/p.cpp" -o "$P/p"
[ "$("$P/p")" = "T 2" ] && echo "g++-16 ok: $("$D/g++-16" -dumpfullversion), reflection program ran"
