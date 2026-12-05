#include "dep/acme.h"
namespace ext { constexpr int h(int) { return 1; } }
namespace legacy { inline int f() { using namespace ::ext; return h(1L); } }
int main() { return legacy::f(); }
