// Declarations Kiln lists in a scope other than where they stand, and
// classes that an elaborated-type-specifier declares.
struct X;
struct Y *p;
struct Z *q, *q2;
enum E : int;
struct S {
  struct W *w;
  struct V;
  friend struct U;
  friend class T1 *g();
  friend void known();
  friend int;
};
void known();
void f(struct Q *a);
struct R r();
using I = struct J *;
using I2 = struct J2 { int a; };
using I3 = struct { int b; };
typedef struct O *OP;
struct { int c; } anon;
struct N1 { int d; } n1, *n2;
void h() {
  struct L *l;
  if (struct K *k = nullptr) {}
  struct L2 { int a; } l2;
  using I4 = struct J4 { int b; };
  struct L5;
  enum { A5, B5 } e5;
}
template <class T, bool B> struct M;
struct N {
  template <class U, bool C> friend struct M;
  template <class U, bool C> friend struct ::M;
  template <class U> friend void fd(U) {}
};
template <class T> struct OO {
  template <class U> friend void OO<U>::gg();
  void gg();
};
int v = 0;
int v1 = __atomic_load_n(&v, 5);
int v2 = __atomic_exchange_n(&v, 1 + 2, 4);
bool v3 = __atomic_compare_exchange_n(&v, &v2, 7, true, 4, 0);
