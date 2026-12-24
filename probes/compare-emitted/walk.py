#!/usr/bin/env python3
"""python3 walk.py [compiler ...]: what compare.py reads when ONE thing changes in the emitted code, and when nothing does.

A line per item, a column per compiler and level (-O0, -O2): `differs`, or `same text` where the compiler writes the identical assembly for
both, so that nothing can differ. Anything else is WRONG: `equal` for two texts, or not `equal` for the same program twice."""
import concurrent.futures, os, shutil, subprocess, sys, tempfile
import pair

# item: (before, after, more text for both)
T = {
'data alignment':('alignas(8) int v = 3;','alignas(64) int v = 3;',''),
'function alignment':('__attribute__((aligned(16))) int f() { return 1; }','__attribute__((aligned(128))) int f() { return 1; }',''),
'section var':('__attribute__((section("aa"))) int v = 3;','__attribute__((section("bb"))) int v = 3;',''),
'section fn':('__attribute__((section("ta"))) int f() { return 1; }','__attribute__((section("tb"))) int f() { return 1; }',''),
'visibility':('int v = 3;','__attribute__((visibility("hidden"))) int v = 3;',''),
'weak':('int v = 3;','__attribute__((weak)) int v = 3;',''),
'comdat (inline)':('__attribute__((used)) int f() { return 1; }','__attribute__((used)) inline int f() { return 1; }',''),
'size bss':('int v[4];','int v[8];',''),
'size data tail zero':('int v[4] = {1};','int v[8] = {1};',''),
'thread_local':('int v = 3;','thread_local int v = 3;',''),
'tls model':('__attribute__((tls_model("local-exec"))) thread_local int v = 3; int g() { return v; }','__attribute__((tls_model("global-dynamic"))) thread_local int v = 3; int g() { return v; }',''),
'data bytes':('int v = 3;','int v = 4;',''),
'string':('const char *v = "ab";','const char *v = "ac";',''),
'relocation':('int a = 1, b = 1; int *p = &a;','int a = 1, b = 1; int *p = &b;',''),
'reloc offset':('int a[4] = {1}; int *p = &a[1];','int a[4] = {1}; int *p = &a[2];',''),
'const (rodata)':('extern const int v = 3;','extern int v = 3;',''),
'internal linkage':('__attribute__((used)) int v = 3;','__attribute__((used)) static int v = 3;',''),
'init priority':('struct S { S(); }; __attribute__((init_priority(200))) S v;','struct S { S(); }; __attribute__((init_priority(300))) S v;',''),
'constructor fn':('int v; __attribute__((constructor(200))) void f() { v = 1; }','int v; __attribute__((constructor(300))) void f() { v = 1; }',''),
'alias target':('extern "C" int a1() { return 1; } extern "C" int a2() { return 1; } int f() __attribute__((alias("a1")));','extern "C" int a1() { return 1; } extern "C" int a2() { return 1; } int f() __attribute__((alias("a2")));',''),
'top-level asm':('asm(".globl q\\nq = 1");','asm(".globl q\\nq = 2");',''),
'exceptions (noexcept)':('void h(); void f() { h(); }','void h(); void f() noexcept { h(); }',''),
'catch type':('void h(); int f() { try { h(); } catch (int) { return 1; } return 0; }','void h(); int f() { try { h(); } catch (long) { return 1; } return 0; }',''),
'typeinfo base':('struct A{virtual ~A();}; struct B{virtual ~B();}; struct C:A{~C();}; C::~C(){}','struct A{virtual ~A();}; struct B{virtual ~B();}; struct C:B{~C();}; C::~C(){}',''),
'symbol version':('extern "C" int f1() { return 1; } asm(".symver f1,f1@V1");','extern "C" int f1() { return 1; } asm(".symver f1,f1@V2");',''),
'no_split/target attr':('int f(int a) { return __builtin_popcount(a); }','__attribute__((target("popcnt"))) int f(int a) { return __builtin_popcount(a); }',''),
'entity missing':('int v = 3; int w = 4;','int v = 3;',''),
'used/retain':('int v = 3;','__attribute__((retain, used)) int v = 3;',''),
'section name quoted':('__attribute__((section("a-a"))) int v = 3;','__attribute__((section("b-b"))) int v = 3;',''),
'section flags (exec)':('__attribute__((section("aa,\\"aw\\",@progbits#"))) int v = 3;','__attribute__((section("aa,\\"awx\\",@progbits#"))) int v = 3;',''),
'section type nobits':('asm(".section zz,\\"aw\\",@progbits\\nzq: .zero 4\\n.text");','asm(".section zz,\\"aw\\",@nobits\\nzq: .zero 4\\n.text");',''),
'section merge flag':('asm(".section zz,\\"aMS\\",@progbits,1\\nzq: .string \\"a\\"\\n.text");','asm(".section zz,\\"a\\",@progbits\\nzq: .string \\"a\\"\\n.text");',''),
'section entsize':('asm(".section zz,\\"aM\\",@progbits,4\\nzq: .long 4\\n.text");','asm(".section zz,\\"aM\\",@progbits,8\\nzq: .long 4\\n.text");',''),
'comdat group name':('asm(".section zz,\\"aG\\",@progbits,g1,comdat\\nzq: .long 4\\n.text");','asm(".section zz,\\"aG\\",@progbits,g2,comdat\\nzq: .long 4\\n.text");',''),
'comdat or none':('asm(".section zz,\\"aG\\",@progbits,g1,comdat\\nzq: .long 4\\n.text");','asm(".section zz,\\"aG\\",@progbits,g1\\nzq: .long 4\\n.text");',''),
'symbol type':('asm(".type zq,@object\\nzq: .long 4");','asm(".type zq,@function\\nzq: .long 4");',''),
'ifunc type':('asm(".type zq,@function\\nzq: ret");','asm(".type zq,@gnu_indirect_function\\nzq: ret");',''),
'protected visibility':('int v = 3;','__attribute__((visibility("protected"))) int v = 3;',''),
'common size':('asm(".comm zq,4,4");','asm(".comm zq,8,4");',''),
'common alignment':('asm(".comm zq,4,4");','asm(".comm zq,4,16");',''),
'strings swapped in two functions':('const char *f() { return "ab"; } const char *g() { return "cd"; }','const char *f() { return "cd"; } const char *g() { return "ab"; }',''),
'other string, both used':('const char *f() { return "ab"; } const char *g() { return "cd"; } const char *h() { return "ab"; }','const char *f() { return "ab"; } const char *g() { return "cd"; } const char *h() { return "cd"; }',''),
'floating constants swapped':('double f(double x) { return x * 1.7; } double g(double x) { return x * 2.9; }','double f(double x) { return x * 2.9; } double g(double x) { return x * 1.7; }',''),
'exception tables swapped':('void h(); int f() { try { h(); } catch (int) { return 1; } return 0; } int g() { try { h(); } catch (long) { return 1; } return 0; }','void h(); int f() { try { h(); } catch (long) { return 1; } return 0; } int g() { try { h(); } catch (int) { return 1; } return 0; }',''),
'exception specification table':('void h(); void h2(); void f() { try { h(); } catch (...) { } h2(); }','void h(); void h2(); void f() { try { h(); h2(); } catch (...) { } }',''),
'jump tables swapped':('void a0();void a1();void a2();void a3();void a4();void a5(); void f(int i) { switch (i) { case 0:a0();break;case 1:a1();break;case 2:a2();break;case 3:a3();break;case 4:a4();break;case 5:a5();break; } }','void a0();void a1();void a2();void a3();void a4();void a5(); void f(int i) { switch (i) { case 1:a0();break;case 0:a1();break;case 2:a2();break;case 3:a3();break;case 4:a4();break;case 5:a5();break; } }',''),
'two statics of one name':('int *f(int i) { if (i) { static int x = 1; return &x; } { static int x = 2; return &x; } }','int *f(int i) { if (i) { static int x = 2; return &x; } { static int x = 1; return &x; } }',''),
'two statics, other one read':('int *f(int i) { int *p, *q; { static int x = 1; p = &x; } { static int x = 2; q = &x; } return i ? p : q; }','int *f(int i) { int *p, *q; { static int x = 1; p = &x; } { static int x = 2; q = &x; } return i ? q : p; }',''),
'two statics, always the other':('int *f() { int *p, *q; { static int x = 1; p = &x; } { static int x = 2; q = &x; } *q = 5; return p; }','int *f() { int *p, *q; { static int x = 1; p = &x; } { static int x = 2; q = &x; } *q = 5; return q; }',''),
'thread_local dynamic':('int h(); thread_local int v = h(); int g() { return v; }','int h(); __thread int v; int g() { return v; }',''),
'destructor at exit':('struct S { S(); ~S(); }; S v;','struct S { S(); ~S(); }; S &v = *new S;',''),
'order of start-up':('int h(int); int a = h(1); int b = h(2);','int h(int); int b = h(2); int a = h(1);',''),
'order of constructor functions':('int v; __attribute__((constructor)) void f1() { v = 1; } __attribute__((constructor)) void f2() { v = 2; }','int v; __attribute__((constructor)) void f2() { v = 2; } __attribute__((constructor)) void f1() { v = 1; }',''),
'bit value in struct':('struct S { unsigned a : 3, b : 5; }; S v = {1, 2};','struct S { unsigned a : 4, b : 4; }; S v = {1, 2};',''),
'float bytes':('double v = 1.5;','double v = 1.25;',''),
'wide string':('const wchar_t *v = L"ab";','const wchar_t *v = L"ac";',''),
'string with nul':('extern const char v[] = "a\\0b";','extern const char v[] = "a\\0c";',''),
'string without end':('char v[2] = {1, 2}; char w[3] = {3, 4, 0};','char v[2] = {1, 2}; char w[3] = {3, 4, 1};',''),
'hash sign in a string':('const char *v = "a # b";','const char *v = "a # c";',''),
'inline asm comment':('void f() { asm("nop # 1"); }','void f() { asm("ud2 # 1"); }',''),
'weak reference':('__attribute__((weak)) int h(); bool f() { return &h; }','int h(); bool f() { return &h; }',''),
'cold attribute':('void h(int); __attribute__((cold)) void f() { h(1); }','void h(int); void f() { h(1); }',''),
'vtable order':('struct A { virtual void a(); virtual void b(); }; void A::a() {} void A::b() {}','struct A { virtual void b(); virtual void a(); }; void A::a() {} void A::b() {}',''),
'virtual slot called':('struct A { virtual void a(); virtual void b(); }; void f(A *p) { p->a(); }','struct A { virtual void a(); virtual void b(); }; void f(A *p) { p->b(); }',''),
'inline asm in two functions swapped':('void f() { asm("1: nop\\n jmp 1b"); } void g() { asm("1: ud2\\n jmp 1b"); }','void f() { asm("1: ud2\\n jmp 1b"); } void g() { asm("1: nop\\n jmp 1b"); }',''),
'pushed section':('asm(".pushsection aa,\\"a\\"\\n.long 1\\n.popsection\\n.pushsection bb,\\"a\\"\\n.long 2\\n.popsection");','asm(".pushsection aa,\\"a\\"\\n.long 2\\n.popsection\\n.pushsection bb,\\"a\\"\\n.long 1\\n.popsection");',''),
'order of destructor functions':('int v; __attribute__((destructor)) void f1() { v = 1; } __attribute__((destructor)) void f2() { v = 2; }','int v; __attribute__((destructor)) void f2() { v = 2; } __attribute__((destructor)) void f1() { v = 1; }',''),
'inline variables initialised':('int h(int); inline int a = h(1); inline int b = h(2); int *p = &a, *q = &b;','int h(int); inline int a = h(2); inline int b = h(1); int *p = &a, *q = &b;',''),
'static with a guard':('int h(int); int f() { static int x = h(1); return x; }','int h(int); int f() { static int x = h(2); return x; }',''),
'lambdas swapped':('int (*f())(int) { auto a = [](int x) { return x + 1; }; auto b = [](int x) { return x + 2; }; (void)b; return a; }','int (*f())(int) { auto a = [](int x) { return x + 1; }; auto b = [](int x) { return x + 2; }; (void)a; return b; }',''),
'offset in a symbol':('extern int a[9]; int *f() { return a + 1; }','extern int a[9]; int *f() { return a + 2; }',''),
}


def go(job):
    n, cc, opt, flags = job
    b, c, more = T[n]
    d, f = tempfile.mkdtemp(), ['-std=c++20', opt, *flags]
    for k, t in (('b', b), ('c', c), ('s', b)):  # one file name in three directories: it can stand in a symbol
        os.mkdir(f'{d}/{k}')
        open(f'{d}/{k}/a.cpp', 'w').write('namespace N { %s }\n%s\nint main() { return 0; }\n' % (t, more))
    v, same = (pair.pair(f'{d}/b/a.cpp', f'{d}/{k}/a.cpp', pair.All('legacy', 'acme'), cc, f)[0] for k in 'cs')
    if v == 'equal':
        x, y = (subprocess.run([cc, '-w', *f, '-S', 'a.cpp', '-o', '-'], cwd=f'{d}/{k}', capture_output=True).stdout for k in 'bc')
        v = 'same text' if x == y and x else 'equal'
    shutil.rmtree(d)
    return v if same == 'equal' else 'the same program twice: ' + same


def run(ccs, flags=()):
    """Prints the table; the number of wrong answers."""
    jobs = [(n, cc, o, flags) for n in T for cc in ccs for o in ('-O0', '-O2')]
    with concurrent.futures.ThreadPoolExecutor(4) as ex:
        got = list(ex.map(go, jobs))
    bad = 0
    print('item', *(f'{cc} {o}' for cc in ccs for o in ('-O0', '-O2')), sep='\t')
    for n in T:
        row = [v for (m, *_), v in zip(jobs, got) if m == n]
        wrong = sum(v not in ('differs', 'same text') for v in row)
        bad += wrong
        print(n, *row, *['<-- WRONG'][:wrong], sep='\t')
    print(len(T), 'items,', bad, 'wrong answers')
    return bad


if __name__ == '__main__':
    sys.exit(bool(run(sys.argv[1:] or ['g++-13', 'clang++-19'])))
