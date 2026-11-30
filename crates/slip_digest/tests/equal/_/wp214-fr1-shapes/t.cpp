#include "side.h"
// WP-214 fix round 1 (review): pattern constructor shapes that must stay determinate and equal (same text both sides).
template<class T> struct Bb { Bb(); Bb(int); };
template<class T> struct S : Bb<T> {
  int a = 1;
  S() = default;
  S(long) = delete;
  S(const S &);
  S(int x) try : Bb<T>(x), a(x) {} catch (...) {}
  template<class U> S(U *, U *);
  using Bb<T>::Bb;
};
template<class T> S<T>::S(const S &) = default;
template<class T> template<class U> S<T>::S(U *, U *) : a(2) {}
template<class T, class U> struct P { int a; P() : a(1) {} };
template<class T> struct P<T, int> { int a; P() : a(2) {} };
template<class T> struct P<T, long> { int a; P() = default; };
void g() { auto l = [](auto) { struct L { int m; L() : m(3) {} }; return L(); }; (void)l; }
S<int> s1; S<int> s2(5); P<int, int> p1; P<char, long> p2;
