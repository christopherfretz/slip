#if !defined(UINT64_MAX)
#define UINT64_MAX 0xffffffffffffffffULL
#endif
#if ABI_CHECK
struct S { unsigned long long n = UINT64_MAX; };
#else
struct S {};
#endif

namespace legacy {
int move();
int stay();
}
