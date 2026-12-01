namespace legacy { enum F : unsigned { fx = 1, fy = 2 }; } namespace acme { struct K { int v; }; }
namespace ext { constexpr bool operator==(legacy::F, legacy::F) { return true; } }
namespace legacy { using ::ext::operator==; }
struct S { legacy::F f; bool operator==(const S &) const = default; };
int main() { return (S{legacy::fx} == S{legacy::fy} ? 0 : 1) + acme::K{}.v; }
