#include "dep/lookup.h"
#define VALUE 1
namespace acme::detail {
struct S {};
int f(S) { return VALUE; }
}
#undef VALUE
#define VALUE 2
int after = VALUE;
int main() { return ::acme::detail::f(::acme::detail::S{}) - 1; }
