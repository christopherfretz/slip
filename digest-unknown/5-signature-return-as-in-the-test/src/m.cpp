#include "dep/d.h"
enum class E { a = 7 };
namespace legacy { inline decltype([] { using enum E; return int(a); }) g() { return {}; } template <class T> int k() { return legacy::g()(); } }
int main() { return legacy::k<int>(); }
