#include "dep/lookup.h"
#define STR(e) #e
#define EX(e) check((e), #e)
namespace legacy::detail {
struct S { int v = 1; };
inline int f(S) { return 1; }
constexpr int k = 1;
}
inline int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }
int g() { struct Q *p = nullptr; return EX(detail::f(S{})) - 1 + (p != nullptr); }
int main() { return EX(detail::f(S{})) - 1 + g(); }
