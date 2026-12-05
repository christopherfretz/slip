#pragma once
namespace legacy {
template <class T> struct V {
  void push(T) {}
  T get() const { return T(); }
  void never() {}
};
struct S {
  template <class T> bool as(T &r) const { r = T(); return true; }
  int n() const { return 0; }
};
struct P { int q; };
}
namespace legacy {
template <class T> void destroy(T *p) { p->~T(); }
}
namespace legacy {
template <class Ptr> auto to_address(const Ptr &P) { return P.operator->(); }
}
