#include "d.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "d.h"
int main() { return run(); }
