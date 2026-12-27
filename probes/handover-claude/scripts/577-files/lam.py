"""WP-577 + WP-569: a lambda in a specialization written outside its namespace, with a name that cannot be respelled (a macro's)."""
import sys; sys.path.insert(0,'$NOTES/577-files')
from lib import run
DEP="#pragma once\nnamespace legacy { struct B { static constexpr int k() { return 4; } }; struct S : B {}; }\n#define DEPK() B::k()\n"
H="[](auto *p) { return p->B::k(); }"
def p(t,s,u): return {'dep/dep.h':DEP,'m.cpp':f'#include "dep/dep.h"\nnamespace legacy {{ {t} }}\n// apart\n// apart\n{s}\nnamespace legacy {{ int unrelated() {{ return 0; }} }}\nint main() {{ legacy::S s; (void)s; return {u} + legacy::unrelated(); }}\n','b.cpp':'namespace legacy { int elsewhere() { return 0; } }\n'}
P=dict(
 lam_var=p('template <class T> inline int v = 1;','template <> inline int legacy::v<int> = [] { return DEPK(); }();','legacy::v<int> * 10 + legacy::v<long>'),
 lam_var_q=p('template <class T> inline int v = 1;',f'template <> inline int legacy::v<int> = {H}(static_cast<legacy::S *>(nullptr));','legacy::v<int> * 10 + legacy::v<long>'),
 lam_var_part=p('template <class T> inline int v = 1;','template <class T> inline int legacy::v<T *> = [] { return DEPK(); }();','legacy::v<int *> * 10 + legacy::v<long>'),
 lam_cls=p('template <class T> struct V { static int k() { return 1; } };','template <> struct legacy::V<int> { static int k() { return [] { return DEPK(); }(); } };','legacy::V<int>::k() * 10 + legacy::V<long>::k()'),
 lam_cls_dmi=p('template <class T> struct V { int m = 1; };','template <> struct legacy::V<int> { int m = [] { return DEPK(); }(); };','legacy::V<int>{}.m * 10 + legacy::V<long>{}.m'),
 lam_cls_static=p('template <class T> struct V { static constexpr int m = 1; };','template <> struct legacy::V<int> { static constexpr int m = [] { return DEPK(); }(); };','legacy::V<int>::m * 10 + legacy::V<long>::m'),
 lam_cls_part=p('template <class T> struct V { static int k() { return 1; } };',f'template <class T> struct legacy::V<T *> {{ static int k() {{ return {H}(static_cast<S *>(nullptr)); }} }};','legacy::V<int *>::k() * 10 + legacy::V<long>::k()'),
 lam_fn=p('template <class T> int k(T) { return 1; }','template <> int legacy::k<int>(int) { return [] { return DEPK(); }(); }','legacy::k(0) * 10 + legacy::k(0L)'),
 plain_var=p('template <class T> inline int v = 1;','template <> inline int legacy::v<int> = DEPK();','legacy::v<int> * 10 + legacy::v<long>'),
 free_var=p('template <class T> inline int v = 1; inline int h() { return 4; }','template <> inline int legacy::v<int> = [] { return h(); }();','legacy::v<int> * 10 + legacy::v<long>'),
)
if __name__=='__main__':
    sel=sys.argv[3].split(',') if len(sys.argv)>3 and sys.argv[3] else list(P)
    run(sys.argv[1],{k:P[k] for k in sel},stds=tuple(sys.argv[2].split(',')),show=len(sys.argv)>4)
