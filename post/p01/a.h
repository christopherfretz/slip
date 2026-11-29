#pragma once
namespace acme {
inline int s() { return 0; }
#ifdef CFG
inline int m() { return 1; }
#endif
}
