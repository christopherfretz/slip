#include "fwd.h"
class legacy::S { };
int legacy::f() { return 1; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
