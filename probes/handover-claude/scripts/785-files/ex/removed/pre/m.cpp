#include "dep/d.h"
namespace legacy { inline int f() { return 7; } }
namespace other { inline int f() { return 50; } }
int g() { using namespace legacy; return f(); }
int h() { using namespace legacy; return f(); }
int main() { return g(); }
