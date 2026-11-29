namespace acme { int x() { return 0; } }
namespace legacy { struct C { enum class E : int; }; enum class C::E : int { a, b }; }
int u() { return (int)legacy::C::E::b; }
