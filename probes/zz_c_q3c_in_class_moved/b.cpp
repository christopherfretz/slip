namespace acme { int x() { return 0; } }
namespace acme {
template <class T> struct Outer { struct Inner { friend int hf(Inner) { return 1; } }; };
Outer<int>::Inner oi;
}
int u() { return hf(acme::oi) + acme::x(); }
