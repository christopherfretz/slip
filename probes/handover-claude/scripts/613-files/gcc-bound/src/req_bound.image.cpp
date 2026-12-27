#include "dep.h"
namespace mason { inline int f() { return 0; } }
constexpr int k(Y, int) { return 7; }
int g() { char a[([](auto x) { using namespace mason; if constexpr (requires { k({}, x); }) return 7; else return 50; }(0))]; return sizeof a; }
int main() { return g() + mason::f(); }
