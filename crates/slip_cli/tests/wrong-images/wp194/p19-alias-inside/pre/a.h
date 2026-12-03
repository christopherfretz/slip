#pragma once
namespace other { inline int v = 1; }
namespace legacy {
namespace al = other;
inline int m() { return 0; }
inline int s() { return al::v; }
inline int m2() { return 0; }
}
