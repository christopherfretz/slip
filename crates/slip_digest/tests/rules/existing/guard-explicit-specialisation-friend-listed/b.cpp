namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; S<int> si; }
namespace acme { struct Tag {}; }
template <> struct acme::S<acme::Tag> { friend int hf2(S) { return 3; } };
namespace acme { int g() { return 2; } acme::S<Tag> st; }
int u() { return hf(acme::si) + hf2(acme::st) + acme::g(); }
