#pragma once
#define VIS __attribute__((visibility("hidden")))
namespace VIS legacy {
#undef VIS
#define VIS __attribute__((deprecated))
inline int m() { return 0; }
inline int s() { return 0; }
inline int m2() { return 0; }
}
