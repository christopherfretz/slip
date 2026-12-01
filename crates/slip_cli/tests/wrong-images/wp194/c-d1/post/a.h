#pragma once
namespace acme::v1 {
inline int m() { return 0; }
#define v1 v2
} namespace legacy::v1 {
inline int s() { return 0; }
} namespace acme::v1 {
inline int m2() { return 0; }
#undef v1
}
