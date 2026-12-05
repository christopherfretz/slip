#include "dep/keep.h"
int f(long) { return 2; }
namespace legacy { inline int f(int) { return 1; } inline int g() { return 0; } }
namespace w { using namespace legacy; }
int main() { using namespace w; return f(0) + legacy::g(); }
