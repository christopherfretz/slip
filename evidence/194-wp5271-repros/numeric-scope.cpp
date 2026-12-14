#if !defined(UINT64_MAX)
#define UINT64_MAX 0xffffffffffffffffULL
#endif
unsigned long long x = UINT64_MAX;

namespace legacy {
int move();
int stay();
}
#ifdef ALT
}
#endif
