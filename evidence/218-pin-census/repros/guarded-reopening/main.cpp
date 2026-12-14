#include "dep/lookup.h"
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
#define IDENT(x) x
int main() { return IDENT(detail::f(S{})) - 1; }
