namespace acme { inline namespace v1 { int x() { return 0; } } }
namespace acme { inline namespace v1 { template <class T> struct S { friend int hf(S) { return 1; } }; S<int> si; } }
int u() { return hf(acme::si) + acme::x(); }
