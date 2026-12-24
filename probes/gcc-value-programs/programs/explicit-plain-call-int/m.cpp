#include "d.h"
namespace legacy {
constexpr int k(Y, int) { return 7; }
template <class T> constexpr int g(T x) { return k({1}, x); }
}
int main() { return legacy::g(0); }
