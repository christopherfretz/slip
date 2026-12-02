#pragma once
#define NSNAME acme
namespace NSNAME {
inline int m() { return 0; }
} namespace legacy {
inline int s() { return 0; }
} namespace acme {
inline int m2() { return 0; }
}
inline int use() { return NSNAME::s() + NSNAME::m(); }
