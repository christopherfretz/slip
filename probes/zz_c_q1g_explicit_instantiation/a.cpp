namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; int x() { return 0; } }
namespace legacy { struct Tag {}; template <class T> struct M { friend int mf(M) { return 2; } }; }
template struct acme::S<legacy::Tag>;
template struct acme::S<long>;
template struct legacy::M<int>;
namespace legacy { int u() { return hf(acme::S<Tag>()) + hf(acme::S<long>()) + mf(M<int>()); } }
