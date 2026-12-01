#pragma once
#define PRE static_assert(true); inline int
namespace legacy {
inline int t() { return 0; }
} namespace acme {
#ifdef A
inline int m() { return 0; }
#else
PRE s() { return 0; }
#endif
}
