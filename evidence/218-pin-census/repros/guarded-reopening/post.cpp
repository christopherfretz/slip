#include "dep/lookup.h"
namespace acme::detail {
struct S {};
int f(S) { return 1; }
}
#define IDENT(x) x
int main() { return IDENT(::acme::detail::f(::acme::detail::S{})) - 1; }
