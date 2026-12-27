"""The programs of README.md. P[name] = {file: text}, with 'opts' (extra options of `slip migrate run`; @SRC@ is the source
directory), 'cc' (the compilers), 'after' (names that stay in the source namespace: the hand-written image of twins.py writes
them as ::legacy::name; None: no hand-written image), 'absent' (units that are linked and not in the database) and 'late' (files
that the build writes after slip has run).

`dep/` is read-only and stays in namespace legacy; everything else is owned and moves from legacy to acme."""

MAIN = '\nint main() { return legacy::run(); }\n'
OS = '''#pragma once
namespace legacy {
struct os { int n = 0; };
inline os &operator<<(os &o, int v) { o.n += v; return o; }
}
'''
SHOW = '#pragma once\n#include "os.h"\nnamespace legacy {\ntemplate <class T> os &show(os &o, const T &t) { return o << t; }\n}\n'
SHIFT_OTHER = '#pragma once\nnamespace other { struct W { int w = 1; }; template <class O> O &operator<<(O &o, const W &) { o.n += 5; return o; } }\n'
W = '#pragma once\nnamespace other { struct W { int w = 1; }; %s}\n'
FIVE = 'template <class T> int operator%(W, T) { return 5; } '
ELEVEN = 'inline int operator%(other::W, int) { return 11; }\n'
USE = '#pragma once\n#include "dep/op.h"\nnamespace legacy {\ntemplate <class T> int use(T t) { return t % 1; }\n}\n'
VALUE = '#pragma once\n#include "dep/os.h"\nnamespace legacy {\nstruct Value { int v = 2; };\ninline os &operator<<(os &o, const Value &x) { o.n += 10 * x.v; return o; }\n}\n#include "dep/%s.h"\n'
THREE = '#include "own.h"\nnamespace legacy {\nstruct K { int k = 3; };\nint run() { return K().k; }\n}' + MAIN


def run(body):
    return '#include "own.h"\nnamespace legacy {\nint run() { %s }\n}' % body + MAIN


P = {}
# --- right programs: an operator leaves the found set of a definition, and every instantiation keeps its answer ---
P['ok_ro_loses_mover'] = {
    'dep/os.h': OS,
    'dep/bits.h': '#pragma once\nnamespace legacy {\ntemplate <class T, int B> struct Bits { static constexpr T Sign = T(1) << (B - 1); };\n}\n',
    'own.h': VALUE % 'bits',
    'a.cpp': run('os o; o << Value() << 1; return o.n + Bits<unsigned, 3>::Sign;'), 'after': ['os', 'Bits']}
P['ok_ro_adl'] = {
    'dep/os.h': OS, 'dep/show.h': SHOW, 'own.h': VALUE % 'show',
    'a.cpp': run('os o; show(o, Value()); return o.n;'), 'after': ['os']}
P['ok_own_loses_dep'] = {
    'dep/os.h': OS,
    'own.h': '#pragma once\n#include "dep/os.h"\nnamespace legacy {\ntemplate <class T> struct Mixin {\n  static int put(os &o) { o << T::name(); return o.n; }\n};\n'
             'struct P : Mixin<P> { static int name() { return 7; } };\n}\n',
    'a.cpp': run('os o; return P::put(o);'), 'after': ['os']}
P['ok_own_addr'] = {
    'dep/be.h': '#pragma once\nnamespace legacy {\ntemplate <class E, class = decltype(E::mark)> E operator&(E a, E b) { return (E)((int)a & (int)b); }\n}\n',
    'own.h': '#pragma once\n#include "dep/be.h"\nnamespace legacy {\nstruct Callee {\n  int k;\n  template <class T, class U = decltype(&T::type)> Callee(T *p) : k(p->type()) {}\n};\n'
             'struct F { int type() { return 9; } };\n}\n',
    'a.cpp': run('F f; Callee c(&f); return c.k;'), 'after': []}
# --- wrong twins: the operator that leaves was selected, through the definition's lookup alone ---
P['bad_ro'] = {
    'dep/os.h': OS, 'dep/show.h': SHOW, 'dep/other.h': SHIFT_OTHER,
    'own.h': '#pragma once\n#include "dep/os.h"\n#include "dep/other.h"\nnamespace legacy {\ninline os &operator<<(os &o, const other::W &) { o.n += 11; return o; }\n}\n#include "dep/show.h"\n',
    'a.cpp': run('os o; show(o, other::W()); return o.n;'), 'after': ['os', 'show']}
P['bad_own'] = {
    'dep/op.h': W % FIVE + 'namespace legacy {\n' + ELEVEN + '}\n', 'own.h': USE,
    'a.cpp': run('return use(other::W());'), 'after': []}
# the same templates, and no unit instantiates them: right
P['ok_ro_unused'] = {**P['bad_ro'], 'a.cpp': THREE, 'after': ['os']}
P['ok_own_unused'] = {**P['bad_own'], 'a.cpp': THREE}
for k in list(P):  # the dependency already opens the destination namespace
    P[k + '_opens'] = {**P[k], 'dep/acme.h': '#pragma once\nnamespace acme { struct dep_only { int d = 0; }; }\n',
                       'a.cpp': '#include "dep/acme.h"\n' + P[k]['a.cpp']}
# the dependency's operator in the destination namespace is gained
P['bad_gained'] = {**P['bad_own'], 'dep/op.h': W % FIVE + 'namespace acme {\n' + ELEVEN + '}\n'}
P['ok_gained_unused'] = {**P['bad_gained'], 'a.cpp': THREE}
# --- wrong twins in which no operator call remains in the instantiation: the lost operator decides something else ---
FORMS = {
    'sfinae': ('template <class T> auto can(T t, int) -> decltype(t % 1, 11) { return 11; }\ntemplate <class T> int can(T, long) { return 5; }\n', 'can(other::W(), 0)'),
    'vsfinae': ('template <class T, class = void> struct has { static constexpr int v = 5; };\n'
                'template <class T> struct has<T, decltype(void(T() % 1))> { static constexpr int v = 11; };\n', 'has<other::W>::v'),
    'concept': ('template <class T> concept Mod = requires(T t) { t % 1; };\ntemplate <class T> int pick(T) { if constexpr (Mod<T>) return 11; else return 5; }\n', 'pick(other::W())'),
    'requires': ('template <class T> int pick(T) { return requires(T t) { t % 1; } ? 11 : 5; }\n', 'pick(other::W())'),
    'noexc': ('template <class T> int pick(T t) { return noexcept(t % 1) ? 5 : 11; }\n', 'pick(other::W())'),
    'sizeofx': ('template <class T> int pick(T t) { return (int)sizeof(t % 1) + 7; }\n', 'pick(other::W())'),
}
for n, (template, call) in FORMS.items():
    other = W % ('template <class T> char operator%(W, T) noexcept { return 5; } ' if n in ('noexc', 'sizeofx') else '')
    P['bad_own_' + n] = {
        'dep/op.h': other + 'namespace legacy {\n' + ELEVEN + '}\n',
        'own.h': '#pragma once\n#include "dep/op.h"\nnamespace legacy {\n' + template + '}\n',
        'a.cpp': run('return %s;' % call), 'after': []}
    P['bad_ro_' + n] = {
        'dep/other.h': other, 'dep/t.h': '#pragma once\nnamespace legacy {\n' + template + '}\n',
        'own.h': '#pragma once\n#include "dep/other.h"\nnamespace legacy {\n' + ELEVEN + '}\n#include "dep/t.h"\n',
        'a.cpp': run('return %s;' % call), 'after': ['can', 'has', 'pick']}
# --- range-for in a template: the found set of the implied != ---
IT = '''namespace other { struct It { const int *p; const int &operator*() const { return *p; } It &operator++() { ++p; return *this; } };
struct R { int a[3] = {1, 2, 4}; It begin() const { return {a}; } It end() const { return {a + 3}; } };
%s }
'''
SUM = 'template <class T> struct Sum { static int of(const T &r) { int s = 0; for (int v : r) s += v; return s; } };\n'
for name, others, lost in (
        # an operator for something else leaves; the iterator's own is found by its argument
        ('ok', 'inline bool operator!=(It a, It b) { return a.p != b.p; }', 'struct Z {};\ninline bool operator!=(Z, Z) { return false; }\n'),
        # the exact match leaves; the other one ends the loop a step earlier
        ('bad', 'struct Any { It i; Any(It x) : i(x) {} };\ninline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }',
         'inline bool operator!=(other::It a, other::It b) { return a.p != b.p; }\n')):
    P[name + '_for_own'] = {
        'dep/op.h': '#pragma once\n' + IT % others + 'namespace legacy {\n' + lost + '}\n',
        'own.h': '#pragma once\n#include "dep/op.h"\nnamespace legacy {\n' + SUM + '}\n',
        'a.cpp': run('return Sum<other::R>::of(other::R());'), 'after': []}
    P[name + '_for_ro'] = {
        'dep/other.h': '#pragma once\n' + IT % others, 'dep/sum.h': '#pragma once\nnamespace legacy {\n' + SUM + '}\n',
        'own.h': '#pragma once\n#include "dep/other.h"\nnamespace legacy {\n' + lost + '}\n#include "dep/sum.h"\n',
        'a.cpp': run('return Sum<other::R>::of(other::R());'), 'after': ['Sum']}
# --- bad_ro, with the wrong instantiation in a second unit that no comparison sees ---
UNSEEN = {**P['bad_ro'],
          'a.cpp': '#include "own.h"\nint far();\nnamespace legacy {\nstruct K { int k = 0; };\nint run() { return far() + K().k; }\n}' + MAIN,
          'w.cpp': '#include "own.h"\nint far() { legacy::os o; legacy::show(o, other::W()); return o.n; }\n', 'after': ['os']}
P['bad_ro_absent'] = {**{k: v for k, v in UNSEEN.items() if k != 'w.cpp'}, '../far/w.cpp': UNSEEN['w.cpp'], 'absent': ['../far/w.cpp']}  # not in the database, not under an --owned path
P['bad_ro_absent_owned'] = {**UNSEEN, 'absent': ['w.cpp']}  # the same, the unit is an owned file
P['bad_own_absent'] = {**P['bad_own'],  # the same for a template in owned text, reached through an owned template of the global namespace
                       'own.h': USE + 'template <class T> int call(T t) { return legacy::use(t); }\n', 'a.cpp': UNSEEN['a.cpp'],
                       '../far/w.cpp': '#include "own.h"\nint far() { return call(other::W()); }\n', 'absent': ['../far/w.cpp']}
P['bad_ro_unparsed'] = {**UNSEEN, 'w.cpp': '#include "late.h"\n' + UNSEEN['w.cpp'], 'late.h': '#pragma once\n', 'late': ['late.h']}  # in it, and does not parse
P['bad_ro_seen'] = UNSEEN  # the control: compared
# --- one reader does not compile after the move, another has a right owned template ---
P['mixed'] = {
    'dep/tn.h': '#pragma once\nnamespace legacy {\ntemplate <class T> int type_size() { return (int)sizeof(T) + 3; }\n}\n', 'dep/os.h': OS,
    'own.h': '#pragma once\n#include "dep/tn.h"\nnamespace legacy {\ntemplate <class D> struct Info {\n  static int name() { return type_size<D>(); }\n};\nstruct P : Info<P> { char c[4]; };\n}\n',
    't.h': P['ok_own_loses_dep']['own.h'].replace('struct P ', 'struct P2 ').replace('Mixin<P>', 'Mixin<P2>'),
    'plain.h': '#pragma once\nnamespace legacy {\nint two();\n}\n',
    'a.cpp': '#include "plain.h"\nnamespace legacy {\nstruct Loc { int v; };\ninline Loc mk(int i) { return Loc{i}; }\nint two() { return mk(2).v; }\n}\n',
    'b.cpp': '#include "plain.h"\n#include "own.h"\nnamespace legacy {\nint run() { return P::name(); }\n}\nint main() { return legacy::two() + legacy::run(); }\n',
    'c.cpp': '#include "plain.h"\n#include "t.h"\nnamespace legacy {\nint three() { os o; return P2::put(o); }\n}\n', 'after': None}
# --- the refusal behind it: a header the build writes, included by a read-only one, skips a group by its own macro ---
P['cfg'] = {
    'dep/x.h': '#pragma once\n#include "../gen/cfg.h"\nnamespace legacy {\ninline int dep() { return 1; }\n}\n',
    'gen/cfg.h': '#pragma once\n#define CHECKS 0\n#if CHECKS\nextern int enabled;\n#else\nextern int disabled;\n#endif\n',
    'own.h': '#pragma once\n#include "dep/x.h"\nnamespace legacy {\ninline int two() { return dep() + 1; }\n}\n',
    'a.cpp': '#include "own.h"\nint main() { return legacy::two(); }\n', 'after': None, 'opts': ['--rebuilt', '@SRC@/gen']}
P['cfg_readonly'] = {
    **{k: v for k, v in P['cfg'].items() if k not in ('gen/cfg.h', 'opts')},
    'dep/x.h': P['cfg']['dep/x.h'].replace('../gen/', 'cfg/'), 'dep/cfg/cfg.h': P['cfg']['gen/cfg.h']}

for v in P.values():
    v['opts'] = ['--closed-world', *v.get('opts', [])]
    v['cc'] = ['clang++-19', 'g++-13']
