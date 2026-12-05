#include "dep/acme.h"
namespace ext { constexpr int h(int) { return 1; } }
namespace hub { using namespace ::ext; }
namespace legacy { inline int f() { using namespace ::hub; return h(1L); } }
int main() { return legacy::f(); }
