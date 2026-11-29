namespace acme { int x() { return 0; } }
namespace acme {
template <class T> struct Outer { struct Inner; };
template <class T> struct Outer<T>::Inner { int v; };
Outer<int>::Inner oi;
}
int u() { return acme::oi.v + acme::x(); }
