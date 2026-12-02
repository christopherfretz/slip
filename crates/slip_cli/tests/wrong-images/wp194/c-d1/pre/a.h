#pragma once
namespace legacy::v1 {
inline int m() { return 0; }
#define v1 v2
inline int s() { return 0; }
inline int m2() { return 0; }
#undef v1
}
