#pragma once
namespace lib {
int resize(int v);
inline int twice(int v) { return resize(resize(v)); }
}  // namespace lib
