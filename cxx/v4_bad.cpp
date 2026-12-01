namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr bool operator==(E, E) { return true; } } }
namespace acme { using ::ext::ops::operator==; } namespace legacy { struct S { ext::E f; bool operator==(const S &) const = default; }; } namespace acme { struct K { int v; }; }
int main() { return (legacy::S{ext::ex} == legacy::S{ext::ey} ? 0 : 1) + acme::K{}.v; }
