namespace acme {
template <class T> struct S;
int hf(S<int>);
template <class T> struct S { friend int hf(S) { return 1; } };
S<int> si;
}
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::si) + acme::hf(acme::si) + legacy::g(); }
