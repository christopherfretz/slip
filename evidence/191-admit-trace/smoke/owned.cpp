#include "lookup.h"
namespace legacy::detail {
struct Number { int n; };
Number &operator+=(Number &, long);
int hash_value(Number);
}
Number &detail::operator+=(Number &a, long b) { a.n += int(b); return a; }
int detail::hash_value(Number a) { return a.n; }
int main() { Number a{1}; return detail::hash_value(a += 3L) - 4; }
