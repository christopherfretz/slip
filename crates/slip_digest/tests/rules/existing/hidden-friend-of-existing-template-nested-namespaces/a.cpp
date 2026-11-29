namespace acme { namespace d1 { namespace d2 { template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } }; S<int> si; } } }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::d1::d2::si) + (acme::d1::d2::si == acme::d1::d2::si) + legacy::g(); }
