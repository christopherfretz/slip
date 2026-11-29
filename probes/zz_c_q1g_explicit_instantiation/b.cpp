namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; int x() { return 0; } }
namespace acme { struct Tag {}; template <class T> struct M { friend int mf(M) { return 2; } }; }
template struct acme::S<acme::Tag>;
template struct acme::S<long>;
template struct acme::M<int>;
namespace acme { int u() { return hf(acme::S<Tag>()) + hf(acme::S<long>()) + mf(M<int>()); } }
