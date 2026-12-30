#!/usr/bin/env python3
"""Cuts the wide database into sections of a few hundred units.

    sections.py DB.json OUT      DB.json is ROOT/wide/compile_commands.json

Writes into the directory OUT:
  sections.json   for each section: name, from, to, destination, owned (paths below ROOT),
                  units (sources below ROOT, one for each command), database
  SECTIONS.md     the table
  db/<name>.json  the section's own compile database (it holds local paths)

A section is a list of directory names. A name `X` of `parts` stands for
lib/X, include/<project>/X and unittests/X; `tools` and `utils` name the
directories there, `include`, `tests` and `files` name what goes by another
name. The generated counterpart below ROOT/build of each is owned too. The
program ends with an error when a unit has no section or two.
"""
import collections
import json
import os
import sys

DISCOVERY = ('A section run is closed world over ITS database: it is a DISCOVERY run (parse failures, plan gaps, '
             'refused readers), never a proof that the tree builds.')

W = str.split
SECTIONS = {
    # clang -> llvm: the destination is full.
    'clang-ast-sema': dict(project='clang', parts=W('''
        AST Basic Sema Support'''),
        include=W('Config CIR'), tools=W('clang-check clang-diff clang-import-test')),
    'clang-analysis': dict(project='clang', parts=W('''
        Analysis CrossTU Index IndexSerialization StaticAnalyzer'''),
        tools=W('clang-extdef-mapping')),
    'clang-codegen-driver': dict(project='clang', parts=W('''
        CodeGen DirectoryWatcher Driver ExtractAPI Frontend FrontendTool InstallAPI Interpreter Parse
        Serialization'''),
        tools=W('''amdgpu-arch clang-installapi clang-linker-wrapper clang-nvlink-wrapper clang-offload-bundler
        clang-offload-packager clang-repl clang-shlib driver nvptx-arch''')),
    'clang-tooling': dict(project='clang', parts=W('''
        APINotes ARCMigrate ASTMatchers Edit Format Lex Rewrite Testing Tooling'''),
        tests=W('Rename libclang'), examples=True,
        tools=W('''apinotes-test arcmt-test c-index-test clang-format clang-fuzzer clang-refactor clang-rename clang-scan-deps
        diagtool libclang''')),
    # llvm -> mason: the destination is empty.
    'llvm-support': dict(project='llvm', parts=W('''
        ADT Demangle Extensions FileCheck LineEditor Option Support TableGen TargetParser Testing WindowsDriver
        WindowsManifest XRay'''), include=W('Config'),
        tools=W('''llvm-cxxfilt llvm-cxxmap llvm-config llvm-dlang-demangle-fuzzer llvm-itanium-demangle-fuzzer
        llvm-microsoft-demangle-fuzzer llvm-mt llvm-rust-demangle-fuzzer llvm-special-case-list-fuzzer llvm-undname
        llvm-xray llvm-yaml-numeric-parser-fuzzer llvm-yaml-parser-fuzzer'''),
        utils=W('FileCheck PerfectShuffle UnicodeData not split-file yaml-bench')),
    'llvm-ir-analysis': dict(project='llvm', parts=W('''
        Analysis AsmParser Bitcode Bitstream IR IRPrinter IRReader Linker ProfileData Remarks'''),
        files=W('''include/llvm/InitializePasses.h include/llvm/LinkAllIR.h include/llvm/LinkAllPasses.h
        include/llvm/Pass.h include/llvm/PassAnalysisSupport.h include/llvm/PassInfo.h include/llvm/PassRegistry.h
        include/llvm/PassSupport.h'''), include_c=True,
        tools=W('''llvm-as llvm-bcanalyzer llvm-c-test llvm-cat llvm-cov llvm-diff llvm-dis llvm-extract llvm-link
        llvm-modextract llvm-opt-report llvm-profdata llvm-remarkutil llvm-sim llvm-stress llvm-tli-checker
        remarks-shlib verify-uselistorder''')),
    'llvm-transforms': dict(project='llvm', parts=W('Frontend FuzzMutate Passes SandboxIR Transforms'),
        tools=W('bugpoint bugpoint-passes llvm-opt-fuzzer llvm-reduce llvm-split opt reduce-chunk-list')),
    'llvm-codegen': dict(project='llvm', parts=W('CodeGen CodeGenData CodeGenTypes LTO'), tests=W('MI MIR'),
        tools=W('llc lli llvm-isel-fuzzer llvm-lto llvm-lto2 lto')),
    'llvm-target-mc': dict(project='llvm', parts=W('MC MCA Target'),
        tools=W('''llvm-cfi-verify llvm-exegesis llvm-mc llvm-mc-assemble-fuzzer llvm-mc-disassemble-fuzzer llvm-mca
        llvm-ml llvm-profgen''')),
    'llvm-debuginfo': dict(project='llvm', parts=W('DWARFLinker DWP DebugInfo Debuginfod'),
        tests=W('DWARFLinkerParallel'),
        tools=W('''dsymutil llvm-debuginfo-analyzer llvm-debuginfod llvm-debuginfod-find llvm-dwarfdump llvm-dwarfutil
        llvm-dwp llvm-gsymutil llvm-pdbutil llvm-symbolizer sancov sanstats''')),
    'llvm-object-jit': dict(project='llvm', parts=W('''
        BinaryFormat ExecutionEngine InterfaceStub ObjCopy Object ObjectYAML TextAPI ToolDrivers WindowsResource'''),
        tests=W('tools'),
        tools=W('''llvm-ar llvm-cvtres llvm-cxxdump llvm-ifs llvm-jitlink llvm-libtool-darwin llvm-lipo llvm-nm
        llvm-objcopy llvm-objdump llvm-rc llvm-readobj llvm-readtapi llvm-rtdyld llvm-shlib llvm-size llvm-strings
        obj2yaml yaml2obj''')),
}


def owned_of(spec, root):
    """Paths below ROOT that exist: directories first named by the source tree, then generated."""
    p = spec['project']
    rel = []
    for x in spec['parts']:
        rel += ['lib/' + x, 'include/%s/%s' % (p, x), 'unittests/' + x]
    rel += ['include/%s/%s' % (p, x) for x in spec.get('include', [])]
    rel += ['unittests/' + x for x in spec.get('tests', [])]
    rel += ['tools/' + x for x in spec.get('tools', [])]
    rel += ['utils/' + x for x in spec.get('utils', [])]
    rel += spec.get('files', [])
    if spec.get('include_c'):
        rel.append('include/%s-c' % p)
    if spec.get('examples'):
        rel.append('examples')
    build = 'build/tools/clang/' if p == 'clang' else 'build/'
    found = ['src/%s/%s' % (p, r) for r in rel] + [build + r for r in rel]
    return [f for f in found if os.path.exists(os.path.join(root, f))]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    db_path, out = os.path.abspath(sys.argv[1]), sys.argv[2]
    root = os.path.dirname(os.path.dirname(db_path))
    db = json.load(open(db_path))
    os.makedirs(os.path.join(out, 'db'), exist_ok=True)
    owned = {n: owned_of(s, root) for n, s in SECTIONS.items()}
    owner = {}
    for n, dirs in owned.items():
        for d in dirs:
            if d in owner:
                sys.exit('sections.py: %s is owned by %s and %s' % (d, owner[d], n))
            owner[d] = n
    parts, lost = collections.defaultdict(list), collections.Counter()
    for e in db:
        rel = os.path.relpath(e['file'], root)
        up, hits = rel, set()
        while up:
            if up in owner:
                hits.add(owner[up])
            up = os.path.dirname(up)
        if len(hits) != 1:
            lost['/'.join(rel.split('/')[:4])] += 1
            continue
        parts[hits.pop()].append((rel, e))
    if lost:
        sys.exit('sections.py: units without a section: %s' % dict(lost))
    result, rows = [], []
    for n, s in SECTIONS.items():
        units = sorted(parts[n], key=lambda x: (x[0], x[1].get('output', '')))
        frm, to = ('clang', 'llvm') if s['project'] == 'clang' else ('llvm', 'mason')
        json.dump([e for _, e in units], open(os.path.join(out, 'db', n + '.json'), 'w'), indent=0)
        files = 0
        for d in owned[n]:
            p = os.path.join(root, d)
            for _, _, fs in ([('', [], [d])] if os.path.isfile(p) else os.walk(p)):
                files += sum(f.endswith(('.h', '.cpp', '.def', '.inc', '.hpp', '.c', '.cc')) for f in fs)
        result.append({'name': n, 'from': frm, 'to': to, 'destination': 'full' if to == 'llvm' else 'empty',
                       'database': 'db/%s.json' % n, 'owned': owned[n], 'units': [r for r, _ in units]})
        rows.append('| `%s` | `%s` | `%s` | %s | %d | %d | %d |' % (
            n, frm, to, result[-1]['destination'], len(units), len(owned[n]), files))
    json.dump(result, open(os.path.join(out, 'sections.json'), 'w'), indent=0)
    counts = [len(r['units']) for r in result]
    with open(os.path.join(out, 'SECTIONS.md'), 'w') as f:
        f.write('# Sections of the wide stand-in\n\n%s\n\n' % DISCOVERY)
        f.write('%d sections, %d units, each in exactly one. "Owned files" counts the C and C++ files below the owned '
                'paths,\nread by a unit or not.\n\n' % (len(result), sum(counts)))
        f.write('| Section | From | To | Destination | Units | Owned paths | Owned files |\n|---|---|---|---|---|---|---|\n')
        f.write('\n'.join(rows) + '\n')
        small = [r['name'] for r in result if len(r['units']) < 300]
        big = [r['name'] for r in result if len(r['units']) > 600]
        f.write('\nUnder 300 units: %s. Over 600: %s.\n' % (', '.join(small) or 'none', ', '.join(big) or 'none'))
    print('sections: %d, units: %d, largest %d, smallest %d' % (len(result), sum(counts), max(counts), min(counts)))
    print('\n'.join(rows))


if __name__ == '__main__':
    main()
