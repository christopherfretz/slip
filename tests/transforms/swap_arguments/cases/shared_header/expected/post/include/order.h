#pragma once
namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
inline bool sorted(int a, int b, int c) { return lib::greater(b, a) && lib::greater(c, b); }
bool below(int v);
