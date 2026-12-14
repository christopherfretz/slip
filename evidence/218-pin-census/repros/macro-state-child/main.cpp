#include "dep/lookup.h"
#define VALUE 1
namespace legacy::detail {
struct S {};
int f(S) { return VALUE; }
}
#undef VALUE
#define VALUE 2
int after = VALUE;
int main() { return detail::f(S{}) - 1; }
