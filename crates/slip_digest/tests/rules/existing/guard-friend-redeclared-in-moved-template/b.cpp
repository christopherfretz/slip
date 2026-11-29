namespace acme { int x() { return 1; } }
namespace acme {
template <class T> struct S { friend int hf(S) { return 1; } };
int hf(S<int>);
S<int> si;
}
int u() { return acme::x() + hf(acme::si) + acme::hf(acme::si); }
