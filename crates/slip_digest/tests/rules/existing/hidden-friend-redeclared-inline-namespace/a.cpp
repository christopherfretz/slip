namespace acme { inline namespace v1 { template <class T> struct S { friend int hf(S) { return 1; } }; int hf(S<int>); S<int> si; } }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::si) + acme::hf(acme::si) + legacy::g(); }
