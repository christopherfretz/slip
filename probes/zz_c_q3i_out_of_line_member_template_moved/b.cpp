namespace acme { int x() { return 0; } }
namespace acme {
template <class T> struct Outer { template <class U> struct In; };
template <class T> template <class U> struct Outer<T>::In { int v; };
Outer<int>::In<long> oi;
}
int u() { return acme::oi.v + acme::x(); }
