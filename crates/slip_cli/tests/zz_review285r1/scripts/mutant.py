"""mutant.py apply|restore <file> <old> <new>: exact one-occurrence replacement with SHA-256 before/after; old/new use Python escapes."""
import hashlib, sys, codecs, shutil
mode, path = sys.argv[1], sys.argv[2]
def sha(p): return hashlib.sha256(open(p, 'rb').read()).hexdigest()
if mode == 'apply':
    old = codecs.decode(sys.argv[3], 'unicode_escape'); new = codecs.decode(sys.argv[4], 'unicode_escape')
    data = open(path, encoding='utf-8').read()
    assert data.count(old) == 1, f'{data.count(old)} occurrences'
    print('before', sha(path)); shutil.copy(path, path + '.orig')
    open(path, 'w', encoding='utf-8').write(data.replace(old, new)); print('mutated', sha(path))
else:
    shutil.move(path + '.orig', path); print('restored', sha(path))
