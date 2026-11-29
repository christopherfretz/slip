namespace acme { int x() { return 0; } }
namespace legacy {
template <class T> struct Outer { template <class U> struct In; };
template <class T> template <class U> struct Outer<T>::In { int v; };
Outer<int>::In<long> oi;
}
int u() { return legacy::oi.v + acme::x(); }
