#!/usr/bin/env python3
import json
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest

PROBE = Path(__file__).resolve().with_name('outside-generators.py')
CLANG = shutil.which('clang-19') or shutil.which('clang') or shutil.which('gcc')


def esc(name):
    return str(name).replace('$','$$').replace(' ','\\ ').replace('#','\\#').replace(':','\\:')


class Outside(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir='/build')
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        self.root = self.base/'root with spaces'
        self.build = self.root/'build'
        self.cwd = self.build/'lib/sub'
        self.cwd.mkdir(parents=True)
        self.src = self.root/'src'
        self.src.mkdir()
        self.header = self.build/'include/header.inc'
        self.header.parent.mkdir()
        self.header.write_text('#define K 7\n')
        self.other = self.build/'lib/sub/literal #$x.inc'
        self.other.write_text('#define Z 2\n')
        self.manifest = self.base/'manifest'
        self.manifest.write_text('build/include/header.inc\nbuild/lib/sub/literal #$x.inc\nbuild/include/header.inc\n')
        self.closure = self.base/'closure'
        self.closure.write_text(str(self.src/'inside.cc')+'\n')
        self.rows = []
        self.add('inside.cc','inside.o')
    def add(self,name,output,extra=(),string=False,src=''):
        p = self.src/name
        p.write_text(src)
        args = [CLANG, *extra, '-I'+str(self.build/'include'), '-c',str(p),'-o',output]
        row = dict(directory=str(self.cwd),file=str(p),output=output)
        if string: row.update(command=shlex.join(args))
        else: row.update(arguments=args)
        self.rows.append(row)
        return p
    def run_probe(self, *opts):
        (self.build/'compile_commands.json').write_text(json.dumps(self.rows))
        def snapshot():
            return [(str(p),p.stat().st_mtime_ns,p.read_bytes() if p.is_file() else None) for p in sorted(self.root.rglob('*'))]
        before = snapshot()
        cp = subprocess.run([sys.executable, '-B', str(PROBE), self.root, self.manifest, self.closure, *opts], capture_output=True, check=True)
        self.assertEqual(snapshot(), before)
        return json.loads(cp.stdout)
    def test_records(self):
        p=self.add('out #4$.cc','out 2.o',string=True)
        (self.cwd/'out 2.o.d').write_text('lib/sub/out\\ 2.o: '+esc(p)+' '+chr(92)+'\n  ../../include/header.inc '+esc(self.other.name)+'\n'+esc(self.other)+':\n')
        self.add('out #4$.cc','out3.o',['-MFflag.d'])
        (self.cwd/'flag.d').write_text('out3.o: '+esc(p)+' ../../include/header.inc\n')
        self.add('inside.cc','inside2.o',['-DOTHER'])
        data=self.run_probe('--jobs','2')
        self.assertTrue(data['coverage_complete'])
        self.assertEqual(data['counts']['depfile_commands'],2)
        self.assertEqual(data['counts']['closure_commands'],2)
        self.assertEqual([e['outside_commands'] for e in data['shared']], [2,1])
        self.assertEqual([e['outside_mains'] for e in data['shared']], [1,1])
        self.assertEqual([e['index'] for e in data['shared'][0]['witnesses']], [1,2])
    def test_mismatch_and_missing(self):
        p=self.add('bad.c','bad.o')
        (self.cwd/'bad.o.d').write_text('bad.o: '+esc(self.src/'inside.cc')+' ../../include/header.inc\n')
        self.add('other.c','other.o')
        (self.cwd/'other.o.d').write_text('unrelated.o: '+esc(p)+' ../../include/header.inc\n')
        self.add('missing.c','missing.o')
        got=self.run_probe()
        self.assertFalse(got['coverage_complete'])
        self.assertEqual(got['shared'],[])
        self.assertEqual(got['counts']['missing_commands'],3)
    def test_scan_preprocessed_assembly(self):
        asm=self.add('assembler.S','assembler.o',['-MD','-MT','oldtarget','-MF','prior.d'],src='#include "header.inc"\n.ascii "x"\n',string=True)
        (self.cwd/'prior.d').write_text('wrong.o: '+esc(asm)+'\n')
        self.add('already.cc','got.o',src='#error must never scan this file\n')
        (self.cwd/'got.o.d').write_text('got.o: '+esc(self.src/'already.cc')+'\n')
        self.add('ordinary.c','ordinary.o',['-Werror','-MP','-MMD'],src='#include "header.inc"\n')
        got=self.run_probe('--scan','--jobs','2')
        self.assertTrue(got['coverage_complete'], got)
        self.assertEqual(got['counts']['scan_commands'],2)
        self.assertEqual(got['counts']['depfile_commands'],1)
        self.assertEqual([w['index'] for w in got['shared'][0]['witnesses']], [1,3])
        self.assertEqual(got['no_outside_evidence'],['build/lib/sub/literal #$x.inc'])
    def test_distinct_commands_sharing_object(self):
        src='#ifdef HIT\n#include "header.inc"\n#endif\n'
        p=self.add('conditional.cc','same.o',['-DHIT'],src=src)
        self.add('conditional.cc','same.o',src=src)
        (self.cwd/'same.o.d').write_text('same.o: '+esc(p)+' ../../include/header.inc\n')
        got=self.run_probe()
        self.assertEqual(got['counts']['missing_commands'],2)
        got=self.run_probe('--scan')
        self.assertEqual(got['counts']['scan_commands'],2)
        self.assertEqual([w['index'] for w in got['shared'][0]['witnesses']],[1])
    def test_scan_error(self):
        self.add('broken.c','broken.o',src='#include "missing.h"\n')
        self.add('unsupported.cc','unsupported.o',['@my.rsp'])
        got=self.run_probe('--scan')
        self.assertFalse(got['coverage_complete'])
        self.assertIn('scan exit',got['missing_commands'][0]['reason'])
        self.assertIn('unsupported scan option',got['missing_commands'][1]['reason'])


if __name__ == '__main__':
    unittest.main()
