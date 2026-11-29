namespace acme { namespace d1 { namespace d2 {
template <class T> struct S;
int hf(S<int>);
template <class T> struct S { friend int hf(S) { return 1; } };
S<int> si;
} } }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::d1::d2::si) + acme::d1::d2::hf(acme::d1::d2::si) + legacy::g(); }
