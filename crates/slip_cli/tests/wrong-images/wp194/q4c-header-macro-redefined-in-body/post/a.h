#pragma once
#define SEP ::
namespace acme SEP v1 {
#undef SEP
#define SEP
inline int m() { return 0; }
} namespace legacy SEP v1 {
inline int s() { return 0; }
} namespace acme SEP v1 {
inline int m2() { return 0; }
}
