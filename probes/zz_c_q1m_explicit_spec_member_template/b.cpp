namespace acme { template <class T> struct S { }; int x() { return 0; } }
namespace acme { struct Tag {}; }
template <> struct acme::S<acme::Tag> { template <class U> struct In { friend int hf(In) { return 1; } }; };
namespace acme { acme::S<Tag>::In<int> si; int u() { return hf(si) + acme::x(); } }
