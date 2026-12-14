#if defined(HIDDEN_VISIBILITY)
#endif
#if !defined(ALT)
#define HIDDEN_VISIBILITY __attribute__((visibility("hidden")))
#else
#define HIDDEN_VISIBILITY
#endif

HIDDEN_VISIBILITY int verify;
#undef HIDDEN_VISIBILITY

namespace legacy {
inline int move() { return 1; }
namespace {
int stay() { return 2; }
int other() { return 3; }
}
}
