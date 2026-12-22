#pragma once
namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
inline bool sorted(int a, int b, int c) { return lib::less(a, b) && lib::less(b, c); }
bool below(int v);
