#include "dep/d.h"
enum class E { a = 7 };
namespace legacy { template <auto F> struct Q { static int q() { return F(); } }; inline int g() { return Q<[] { using enum E; return int(a); }>::q(); } template <class T> int k() { return g(); } }
int main() { return legacy::k<int>(); }
