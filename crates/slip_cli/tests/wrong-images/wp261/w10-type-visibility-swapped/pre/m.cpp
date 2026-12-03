#include "d.h"
namespace legacy __attribute__((type_visibility("hidden"))) {
  int def() { return 1; }
  int und();
  struct C { virtual void v(); static int sm; int inl() { return 2; } };
  void C::v() {}
  int C::sm = 3;
  template <class T> struct TC { static int ts; T get() { return T(); } };
  template <class T> int TC<T>::ts = 4;
  template <class T> T ft(T t) { return t; }
  int var = 5;
  extern int evar;
  inline int ivar = 6;
  inline auto lam = [] { return 7; };
  enum E { e1 };
  inline int uses() { static int local = 8; return und() + TC<int>().get() + TC<int>::ts + ft(1) + evar + ivar + lam() + local; }
  template <> inline long ft<long>(long t) { return t + 1; }
  template struct TC<char>;
}
namespace legacy { int plain() { return uses() + ft(2L); } }
int u() { return legacy::plain(); }
