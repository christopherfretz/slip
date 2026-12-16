#include "dep/lookup.h"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
#include "memory.h"
int main() { return detail::f(S{}) - 1 + marker_8; }
