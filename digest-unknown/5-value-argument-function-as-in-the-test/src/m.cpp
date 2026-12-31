#include "dep/d.h"
enum class E { a = 7 };
namespace legacy { template <auto F> int q() { return F(); } inline int g() { return q<[] { using enum E; return int(a); }>(); } template <class T> int k() { return g(); } }
int main() { return legacy::k<int>(); }
