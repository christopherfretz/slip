#include <algorithm>
namespace legacy { struct P { int n; }; }
template <class T> constexpr int rev(T a) { T b[2] = {a, a}; b[1].n = 9; std::reverse(b, b + 2); return b[0].n; }
inline int f() { return rev(legacy::P{1}); }
#include "sw.h"
int main() { return f(); }
