#include "dep/keep.h"
namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy { namespace lib { using namespace ::ext; inline int k() { return 0; } } }
namespace w { using namespace legacy::lib; }
int main() { using namespace w; return h(1) * 10 + k(); }
