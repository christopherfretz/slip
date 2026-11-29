namespace acme { struct C { enum class E : int; }; enum class C::E : int { a, b }; }
namespace legacy { int y() { return 0; } }
