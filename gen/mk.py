#!/usr/bin/env python3
"""Writes review D's zz_ fixture dirs into rules/owned (args: target dir)."""
import os, sys
T = sys.argv[1]
Y = '#ifndef Y_H\n#define Y_H 1\nnamespace NS { struct CondY { int v; }; }\n#endif\n'
REF = 'use 1 via 1 direct 0\nmade acme::CondY\n'
def main(ns, pre, post):
    return f'#define NS {ns}\n{pre}#include "y.h"\n{post}int u({ns}::CondY* p) {{ return p->v; }}\n'
def case(name, files, ro, refuse, pre='', post='#include "dep.h"\n', note=''):
    d = os.path.join(T, 'zz_' + name)
    os.makedirs(d, exist_ok=True)
    allf = dict(files)
    allf.setdefault('y.h', Y)
    allf['a.cpp'] = main('legacy', pre, post)
    allf['b.cpp'] = main('acme', pre, post)
    allf['readonly.txt'] = '\n'.join(ro) + '\n'
    allf['rules.txt'] = 'relocate legacy => :: acme\n'
    allf['expect-owned.txt'] = '# Every file owned.\n' + REF
    allf['expect.txt'] = (f'# review D {name}: {note}\n' +
                          ('indeterminate <order>\n' if refuse else '') + REF)
    for k, v in allf.items():
        p = os.path.join(d, k)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, 'w') as f: f.write(v)
SKIP = '#ifndef DEP_SKIP_Y\n#include "y.h"\n#endif\n'
INFL = '#ifdef Y_H\n#define DEP_SKIP_Y 1\n#endif\n'
TAIL = 'namespace dep_ns { void take(int); }\n'
# Q1 influence leaving the stack
case('d01-infl-read-in-later-header', {'dep.h': INFL + TAIL, 'dep2.h': SKIP + TAIL},
     ['dep.h', 'dep2.h'], True, post='#include "dep.h"\n#include "dep2.h"\n',
     note='define under influence in dep.h, skip in a later read-only dep2.h')
case('d01b-infl-in-included-read-in-parent', {'dep.h': '#include "dep_cfg.h"\n' + SKIP + TAIL, 'dep_cfg.h': INFL},
     ['dep.h', 'dep_cfg.h'], True, note='influence in included dep_cfg.h, skip in parent dep.h')
case('d01c-infl-include-read-in-sibling', {'dep.h': '#ifdef Y_H\n#include "dep_skip.h"\n#endif\n' + TAIL,
     'dep_skip.h': '#define DEP_SKIP_Y 1\n', 'dep2.h': SKIP + TAIL},
     ['dep.h', 'dep_skip.h', 'dep2.h'], True, post='#include "dep.h"\n#include "dep2.h"\n',
     note='influenced inclusion defines; skip in later sibling')
# Q1 __has_include / defined
case('d02-has-include-defined-infl', {'dep.h': INFL + '#if __has_include("y.h") && !defined(DEP_SKIP_Y)\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h'], True, note='__has_include && !defined(influenced)')
case('d02b-defined-no-parens', {'dep.h': INFL + '#if !defined DEP_SKIP_Y\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h'], True, note='!defined NAME without parens')
case('d02c-infl-via-has-include-and', {'dep.h': '#if __has_include("y.h") && defined(Y_H)\n#define DEP_SKIP_Y 1\n#endif\n' + SKIP + TAIL},
     ['dep.h'], True, note='influence group #if __has_include && defined(owned)')
case('d02d-infl-via-or', {'dep.h': '#if defined(DEP_NEVER) || defined(Y_H)\n#define DEP_SKIP_Y 1\n#endif\n' + SKIP + TAIL},
     ['dep.h'], True, note='influence group #if a || owned')
# Q1 influenced macro only in later #elif of a different chain
case('d03-later-elif-other-chain', {'dep.h': INFL + '#if defined(DEP_NEVER)\nint dep_never;\n#elif !defined(DEP_SKIP_Y)\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h'], True, note='influenced name read only in a later #elif of another chain')
case('d03b-later-elif-after-taken-if', {'dep.h': INFL + '#if 1\nint dep_one;\n#elif !defined(DEP_SKIP_Y)\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h'], False, note='#elif not evaluated after #if 1: same in both builds')
case('d03c-else-of-infl-read', {'dep.h': INFL + '#ifdef DEP_SKIP_Y\nint dep_skip;\n#else\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h'], True, note='#else after a taken #ifdef of the influenced name')
# Q1 influenced include reached again later uninfluenced
G = '#ifndef DEP_SKIP_H\n#define DEP_SKIP_H\n#define DEP_SKIP_Y 1\n#endif\n'
case('d04-guarded-infl-first', {'dep.h': '#ifdef Y_H\n#include "dep_skip.h"\n#endif\n' + TAIL, 'dep_skip.h': G,
     'dep2.h': '#include "dep_skip.h"\n' + SKIP + TAIL}, ['dep.h', 'dep_skip.h', 'dep2.h'], False,
     post='#include "dep.h"\n#include "dep2.h"\n',
     note='influenced first inclusion, then dep2.h includes it itself: dep2 build defines it too (over-refusal if refused)')
case('d04b-guarded-clean-first', {'dep.h': '#ifdef Y_H\n#include "dep_skip.h"\n#endif\n' + SKIP + TAIL, 'dep_skip.h': G,
     'dep0.h': '#include "dep_skip.h"\n'}, ['dep.h', 'dep_skip.h', 'dep0.h'], False,
     post='#include "dep0.h"\n#include "dep.h"\n',
     note='clean inclusion first through dep0.h, influenced second skipped: limit (iv)')
case('d04c-once-infl-first-read-in-parent', {'dep.h': '#ifdef Y_H\n#include "dep_skip.h"\n#endif\n#include "dep_skip.h"\n' + SKIP + TAIL,
     'dep_skip.h': '#pragma once\n#define DEP_SKIP_Y 1\n'}, ['dep.h', 'dep_skip.h'], False,
     note='pragma once, influenced then unconditional include in the same dep.h: dep build defines it (over-refusal if refused)')
case('d04d-import-infl', {'dep.h': '#ifdef Y_H\n#import "dep_skip.h"\n#endif\n' + SKIP + TAIL,
     'dep_skip.h': '#define DEP_SKIP_Y 1\n'}, ['dep.h', 'dep_skip.h'], True,
     note='#import under influence')
# Q1 #line and #pragma inside influenced group
case('d06-line-in-infl', {'dep.h': '#ifdef Y_H\n#line 200 "y.h"\n#define DEP_SKIP_Y 1\n#endif\n' + SKIP + TAIL},
     ['dep.h'], True, note='#line naming the owned file inside the influenced group')
case('d06b-line-before-skip', {'dep.h': INFL + '#line 1 "zz_other.h"\n' + SKIP + TAIL},
     ['dep.h'], True, note='#line between the influence and the skip')
case('d06c-pragmas-in-infl-include', {'dep.h': '#ifdef Y_H\n#include "dep_skip.h"\n#endif\n' + SKIP + TAIL,
     'dep_skip.h': '#pragma once\n#pragma GCC system_header\n#pragma clang diagnostic push\n#define DEP_SKIP_Y 1\n#pragma clang diagnostic pop\n'},
     ['dep.h', 'dep_skip.h'], True, note='pragma once, system_header, diagnostic in an influenced inclusion')
# Q1 _Pragma push/pop in an expansion
P = '#define DEP_PUSH _Pragma("push_macro(\\"DEP_WANT_Y\\")")\n#define DEP_POP _Pragma("pop_macro(\\"DEP_WANT_Y\\")")\n'
case('d07-pragma-push-in-expansion-infl', {'dep_cfg.h': '#define DEP_WANT_Y 1\n',
     'dep.h': P + '#ifdef Y_H\nDEP_PUSH\n#endif\n#undef DEP_WANT_Y\nDEP_POP\n#ifndef DEP_WANT_Y\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h', 'dep_cfg.h'], True, post='#include "dep_cfg.h"\n#include "dep.h"\n',
     note='influenced _Pragma push in an expansion, read-only pop')
case('d07b-pragma-in-macro-arg-infl', {'dep_cfg.h': '#define DEP_WANT_Y 1\n',
     'dep.h': '#define DEP_ID(...) __VA_ARGS__\nDEP_ID(\n#ifdef Y_H\n_Pragma("push_macro(\\"DEP_WANT_Y\\")")\n#endif\n)\n#undef DEP_WANT_Y\n#pragma pop_macro("DEP_WANT_Y")\n#ifndef DEP_WANT_Y\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h', 'dep_cfg.h'], True, post='#include "dep_cfg.h"\n#include "dep.h"\n',
     note='_Pragma push in a macro argument inside an influenced group (embedded directive)')
case('d07c-owned-pop-via-owned-macro', {'dep_cfg.h': '#define DEP_WANT_Y 1\n',
     'dep.h': '#ifdef DEP_WANT_Y\n#include "y.h"\n#endif\n' + TAIL},
     ['dep.h', 'dep_cfg.h'], True,
     post='#define OWN_POP _Pragma("pop_macro(\\"DEP_WANT_Y\\")")\n#pragma push_macro("DEP_WANT_Y")\n#include "dep_cfg.h"\nOWN_POP\n#include "dep.h"\n',
     note='owned pop through an owned macro expansion ends the read-only definition')
# Q1 deep chain 20
chain = '#ifdef Y_H\n#define D1 1\n#endif\n' + ''.join(f'#ifdef D{i}\n#define D{i+1} 1\n#endif\n' for i in range(1, 20)) + '#ifndef D20\n#include "y.h"\n#endif\n'
case('d08-deep-chain-20', {'dep.h': chain + TAIL}, ['dep.h'], True, note='20 levels of read-only derivation')
files = {f'dep{i}.h': f'#ifdef D{i}\n#define D{i+1} 1\n#endif\n#include "dep{i+1}.h"\n' for i in range(1, 20)}
files['dep20.h'] = '#ifndef D20\n#include "y.h"\n#endif\n'
files['dep.h'] = '#ifdef Y_H\n#define D1 1\n#endif\n#include "dep1.h"\n' + TAIL
case('d08b-deep-chain-20-files', files, ['dep.h'] + [f'dep{i}.h' for i in range(1, 21)], True, note='20 levels across 20 nested headers')
# Q2 WA-C2
CFG = {'dep_cfg.h': '#define DEP_WANT_Y 1\n', 'dep.h': '#ifdef DEP_WANT_Y\n#include "y.h"\n#endif\n' + TAIL}
case('e01-push-cleared-pop-after-owned-redef', CFG, ['dep.h', 'dep_cfg.h'], True,
     post='#include "dep_cfg.h"\n#undef DEP_WANT_Y\n#pragma push_macro("DEP_WANT_Y")\n#define DEP_WANT_Y 2\n#pragma pop_macro("DEP_WANT_Y")\n#include "dep.h"\n',
     note='push of a cleared name, owned redefine, pop')
case('e01b-ro-push-cleared-ro-redef-pop', dict(CFG, **{'dep_mid.h': '#pragma push_macro("DEP_WANT_Y")\n#define DEP_WANT_Y 3\n#pragma pop_macro("DEP_WANT_Y")\n'}),
     ['dep.h', 'dep_cfg.h', 'dep_mid.h'], True,
     post='#include "dep_cfg.h"\n#undef DEP_WANT_Y\n#include "dep_mid.h"\n#include "dep.h"\n',
     note='owned undef, then read-only push/define/pop restores undefined')
case('e04-cleared-then-ro-define-in-skipped', dict(CFG, **{'dep_mid.h': '#if 0\n#define DEP_WANT_Y 1\n#endif\n'}),
     ['dep.h', 'dep_cfg.h', 'dep_mid.h'], True,
     post='#include "dep_cfg.h"\n#undef DEP_WANT_Y\n#include "dep_mid.h"\n#include "dep.h"\n',
     note='cleared, read-only define only inside a skipped group')
case('e06-ro-push-owned-pop-steal', dict(CFG, **{'dep_mid.h': '#define DEP_WANT_Y 1\n#pragma push_macro("DEP_WANT_Y")\n', 'dep_end.h': '#pragma pop_macro("DEP_WANT_Y")\n'}),
     ['dep.h', 'dep_cfg.h', 'dep_mid.h', 'dep_end.h'], True,
     post='#pragma push_macro("DEP_WANT_Y")\n#include "dep_mid.h"\n#pragma pop_macro("DEP_WANT_Y")\n#include "dep_end.h"\n#include "dep.h"\n',
     note='owned push, read-only define+push, owned pop steals, read-only pop')
case('e07-ro-push-owned-undef-ro-pop', dict(CFG, **{'dep.h': '#ifndef DEP_WANT_Y\n#include "y.h"\n#endif\n' + TAIL, 'dep_mid.h': '#pragma push_macro("DEP_WANT_Y")\n', 'dep_end.h': '#pragma pop_macro("DEP_WANT_Y")\n'}),
     ['dep.h', 'dep_cfg.h', 'dep_mid.h', 'dep_end.h'], False,
     post='#include "dep_cfg.h"\n#include "dep_mid.h"\n#undef DEP_WANT_Y\n#include "dep_end.h"\n#include "dep.h"\n',
     note='ro push, owned undef, ro pop restores: dep build same (determinate correct)')
case('e08-owned-define-ro-undef-owned-define', dict(CFG),
     ['dep.h', 'dep_cfg.h'], True,
     post='#include "dep_cfg.h"\n#undef DEP_WANT_Y\n#define DEP_WANT_Y 2\n#undef DEP_WANT_Y\n#define DEP_WANT_Y 3\n#undef DEP_WANT_Y\n#include "dep.h"\n',
     note='alternating owned undef/define (s01b extended)')
