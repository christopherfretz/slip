namespace acme { int x() { return 0; } }
namespace legacy {
int g(int);
template <class T> struct Outer { struct Inner; };
template <class T> struct Outer<T>::Inner { friend int g(int); };
Outer<int>::Inner oi;
int g(int) { return 1; }
}
int u() { return legacy::g(1) + acme::x(); }
