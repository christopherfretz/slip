#define REDECL(T) int hf(T);
namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; REDECL(S<int>) S<int> si; }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::si) + acme::hf(acme::si) + legacy::g(); }
