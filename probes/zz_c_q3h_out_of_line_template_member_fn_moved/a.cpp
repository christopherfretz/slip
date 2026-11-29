namespace acme { int x() { return 0; } }
namespace legacy {
template <class T> struct Outer { int f(); static int s; };
template <class T> int Outer<T>::f() { return 1; }
template <class T> int Outer<T>::s = 2;
Outer<int> oi;
}
int u() { return legacy::oi.f() + acme::x(); }
