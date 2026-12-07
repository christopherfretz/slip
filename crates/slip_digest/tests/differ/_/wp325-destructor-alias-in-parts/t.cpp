// std: c++20
#include "side.h"
// WP-325, spec/digest.md §2.4 (a written destructor type) and Kiln §18.4:
// the companion Type row of a destructor named through a member alias
// is compared in a default argument, an exception specification and a
// body. Both aliases select `Impl::~Impl()`.
struct Impl { ~Impl() {} };
struct S { using First = Impl; };
#ifdef B
#define NAME Q
#else
#define NAME P
#endif
template<class T> struct X {
  using P = typename T::First;
  using Q = typename T::First;
  static P *get();
  int f(int a = (get()->~NAME(), 0)) { return a; }
  void h() noexcept(noexcept(get()->~NAME())) {}
  void k() { get()->~NAME(); }
};
int use() { X<S>().h(); X<S>().k(); return X<S>().f(); }
