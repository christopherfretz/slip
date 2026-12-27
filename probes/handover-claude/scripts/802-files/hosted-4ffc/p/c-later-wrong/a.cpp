#include "dep/dep.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/dep.h"
int main() { return run(); }
