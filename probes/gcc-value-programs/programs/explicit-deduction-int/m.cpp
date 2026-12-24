#include "d.h"
namespace legacy {
constexpr int k(Y, int) { return 7; }
template <class T> constexpr auto h(T x, int) -> decltype(k({1}, x)) { return 7; }
template <class T> constexpr int h(T, long) { return 50; }
template <class T> constexpr int g(T x) { return h(x, 0); }
}
int main() { return legacy::g(0); }
