namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; S<int> si; }
namespace acme { int hf(S<int>); int g() { return 2; } }
int u() { return hf(acme::si) + acme::hf(acme::si) + acme::g(); }
