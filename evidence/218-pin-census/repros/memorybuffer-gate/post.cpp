#include "dep/lookup.h"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace acme::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
#include "memory.h"
int main() { return ::acme::detail::f(::acme::detail::S{}) - 1 + marker_8; }
