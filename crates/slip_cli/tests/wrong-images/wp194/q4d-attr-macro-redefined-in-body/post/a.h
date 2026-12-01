#pragma once
#define VIS __attribute__((visibility("hidden")))
namespace VIS acme {
#undef VIS
#define VIS __attribute__((deprecated))
inline int m() { return 0; }
} namespace VIS legacy {
inline int s() { return 0; }
} namespace VIS acme {
inline int m2() { return 0; }
}
