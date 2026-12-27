#include "dep/dep.h"
namespace legacy { inline int f() { return 0; } constexpr int k(Y, int) { return 7; }
template <class T> auto can(T x, int) -> decltype(k({}, x), 1) { return 7; }
template <class T> int can(T, long) { return 50; }
int g() { return can(0, 0); } }
int main() { return legacy::g() + legacy::f(); }
