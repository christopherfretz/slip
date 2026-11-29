namespace acme { template <class T> struct S { }; int x() { return 0; } }
namespace legacy { struct Tag {}; }
template <> struct acme::S<legacy::Tag> { template <class U> struct In { friend int hf(In) { return 1; } }; };
namespace legacy { acme::S<Tag>::In<int> si; int u() { return hf(si) + acme::x(); } }
