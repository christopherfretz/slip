#pragma once
#define NSNAME legacy
namespace NSNAME {
inline int m() { return 0; }
inline int s() { return 0; }
inline int m2() { return 0; }
}
inline int use() { return NSNAME::s() + NSNAME::m(); }
