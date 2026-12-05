import os, re, sys
root = sys.argv[1]
# file-scope (column 0) definitions or declarations whose declarator-id is llvm::name (not llvm::Class::name)
pat = re.compile(r'^(?![ \t#/}])[^;=(]*?\bllvm::(?:[a-z_]\w*::)*([A-Za-z_]\w*)\s*\(')
patv = re.compile(r'^(?![ \t#/}])[^;(]*?\bllvm::([A-Za-z_]\w*)\s*(=|;|\{|\()')
files = defs = uses = files_with = 0
lines_total = 0
for dp, dn, fn in os.walk(root):
    for f in fn:
        if not f.endswith(('.cpp', '.cc')): continue
        p = os.path.join(dp, f)
        try: text = open(p, encoding='utf-8', errors='replace').read().split('\n')
        except OSError: continue
        files += 1; lines_total += len(text)
        names = {}
        for i, line in enumerate(text):
            m = pat.match(line)
            if m and 'operator' not in line and not line.startswith(('using', 'return', 'namespace', 'template', 'extern template')):
                # skip class-qualified: llvm::Foo::bar -> the regexp's middle group only allows lower-case namespaces
                names.setdefault(m.group(1), i)
        if names:
            files_with += 1; defs += len(names)
            for n, at in names.items():
                r = re.compile(r'(?<![\w>.])' + re.escape(n) + r'\s*[(<]')
                for line in text[at + 1:]:
                    s = line.lstrip()
                    if s.startswith('//'): continue
                    uses += len(r.findall(line))
print(f'files {files} lines {lines_total} files_with_file_scope_llvm_defs {files_with} names_defined {defs} later_uses_same_file {uses}')
