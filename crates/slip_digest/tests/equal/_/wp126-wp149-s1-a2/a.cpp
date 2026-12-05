// std: c++20
// WP-126 / WP-149 S1 (a2): `friend int f<int>(int);` in a class template verifies under rename f -> g.
namespace n {
template <class T> int f(T x) { return (int)x; }
template <class U> class B { int p = 0; friend int f<int>(int); };
}
int u() { n::B<char> b; (void)b; return n::f(1); }
