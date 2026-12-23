#include "dep/dep.h"
extern "C" const int k = 7;
namespace legacy {
template <int N> int t() { return N; }
int g() { return t<k>(); }
}
int main() { return legacy::g(); }
