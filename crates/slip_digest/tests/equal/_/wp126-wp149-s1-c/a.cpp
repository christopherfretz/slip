// std: c++20
// WP-126 / WP-149 S1 (c): `friend int B::f(const X&);` in a class template verifies under rename f -> g.
namespace n {
class X;
struct B { int f(const X&); };
template <class T> class Y { int p = 3; friend int B::f(const X&); };
class X { int p = 3; friend int n::B::f(const X&); };
int B::f(const X& x) { Y<int> y; (void)y; return x.p; }
}
int u() { n::B b; n::X* x = nullptr; return x ? b.f(*x) : 0; }
