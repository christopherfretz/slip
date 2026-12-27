#include "dep/d.h"
namespace acme { inline int f() { return 7; } }
namespace other { inline int f() { return 50; } }
int g() { using namespace other; return f(); }
int main() { return g(); }
