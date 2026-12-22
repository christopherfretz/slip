#pragma once
namespace lib {
int scale(int v);
inline int twice(int v) { return scale(scale(v)); }
}  // namespace lib
