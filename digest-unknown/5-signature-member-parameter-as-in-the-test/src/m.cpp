#include "dep/d.h"
enum class E { a = 7 };
namespace legacy { struct X { int g(decltype([] { using enum E; return int(a); }) f) { return f(); } }; template <class T> int k() { return X().g({}); } }
int main() { return legacy::k<int>(); }
