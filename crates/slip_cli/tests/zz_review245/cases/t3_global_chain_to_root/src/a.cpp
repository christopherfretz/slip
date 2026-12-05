#include "dep/keep.h"
int f(long) { return 2; }
namespace legacy { inline int f(int) { return 1; } }
namespace w { using namespace legacy; }
namespace w2 { using namespace w; }
using namespace w2;
int main() { return f(0); }
