#include "eq.h"
namespace legacy {
struct M { int n; constexpr operator int() const { return n; } };
struct S { M m; bool operator==(const S &) const = default; };
}
int main() { legacy::S a{{1}}, b{{1}}; return a == b ? 2 : 1; }
