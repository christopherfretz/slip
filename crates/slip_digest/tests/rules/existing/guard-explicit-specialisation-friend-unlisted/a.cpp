namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; S<int> si; }
namespace legacy { struct Tag {}; }
template <> struct acme::S<legacy::Tag> { friend int hf2(S) { return 3; } };
namespace legacy { int g() { return 2; } acme::S<Tag> st; }
int u() { return hf(acme::si) + hf2(legacy::st) + legacy::g(); }
