#pragma once
namespace other { inline int v = 1; }
namespace acme {
namespace al = other;
inline int m() { return 0; }
} namespace legacy {
inline int s() { return al::v; }
} namespace acme {
inline int m2() { return 0; }
}
