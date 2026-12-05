#include "dep/keep.h"
namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy { namespace lib { using namespace ::ext; inline int k() { return 0; } } }
int main() { using namespace legacy::lib; return h(1) * 10 + k(); }
