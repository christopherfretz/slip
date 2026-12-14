#include "dep/lookup.h"
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
#define acme temporary_macro
int acme;
#undef acme
int main() { return detail::f(S{}) - 1 + temporary_macro; }
