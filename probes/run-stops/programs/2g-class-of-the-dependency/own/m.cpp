#include "d.h"
namespace legacy { int f(struct D d) { return d.v; } }
int g(struct legacy::D d) { return legacy::f(d); }
int main() { return g({}); }
