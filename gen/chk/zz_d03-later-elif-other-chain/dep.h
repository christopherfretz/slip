#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#if defined(DEP_NEVER)
int dep_never;
#elif !defined(DEP_SKIP_Y)
#warning DEPINC
#endif
namespace dep_ns { void take(int); }
