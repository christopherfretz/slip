#include "dep/lookup.h"
namespace acme::detail {
struct S {};
int f(S) { return 1; }
}
#define acme temporary_macro
int acme;
#undef acme
int main() { return ::acme::detail::f(::acme::detail::S{}) - 1 + temporary_macro; }
