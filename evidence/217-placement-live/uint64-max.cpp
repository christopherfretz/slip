#include <stdint.h>

#if !defined(UINT64_MAX)
#define UINT64_MAX 0xffffffffffffffffULL
#endif

namespace legacy {
unsigned long long value() { return UINT64_MAX; }
int stay();
}
