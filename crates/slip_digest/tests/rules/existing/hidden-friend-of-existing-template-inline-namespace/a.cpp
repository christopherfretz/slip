namespace acme { inline namespace v1 { template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } }; S<int> si; } }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::si) + (acme::si == acme::si) + legacy::g(); }
