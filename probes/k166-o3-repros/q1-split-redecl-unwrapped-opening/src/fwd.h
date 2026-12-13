#pragma once
namespace legacy {
struct Sem;
inline int keep1() { return 1; }
#if 1
inline int keep2() { return 2; }
#else
inline int keep2() { return 3; }
#endif
inline int other() { return 0; }
}
