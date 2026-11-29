namespace acme { int x() { return 0; } }
namespace acme { struct C { enum class E : int; }; enum class C::E : int { a, b }; }
int u() { return (int)acme::C::E::b; }
