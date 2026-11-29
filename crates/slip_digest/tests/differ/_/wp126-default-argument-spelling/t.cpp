// std: c++20
#include "side.h"
// WP-126 item 2: a `default_argument` unit holds a spelling fact (`Fact::Chosen` from `decltype(new (1) T)`) and writes its spelling list (`demand::write_part`).
using size_t = decltype(sizeof(0));
struct S {
  static void* operator new(size_t, long);
#ifdef B
  static void* operator new(size_t, int);
#endif
};
template<class T> struct A {
  void m(T* p = static_cast<decltype(new (1) T)>(nullptr)) { (void)p; }
};
void u() { A<S> a; a.m(); }
