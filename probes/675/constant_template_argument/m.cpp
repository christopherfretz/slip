#include "dep/dep.h"
extern "C" constexpr int c(int v) { return v; }
namespace legacy {
template <int N> int t() { return N; }
int g() { return t<c(7)>(); }
}
int main() { return legacy::g(); }
