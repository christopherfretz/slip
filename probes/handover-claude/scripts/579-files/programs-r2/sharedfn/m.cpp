#include "fwd.h"
namespace legacy { int HEAD() { return 3; } int u2(); int uu() { return u2(); } }
namespace legacy { int other() { return 1; } }
void legacy::keep() { }
int main() { return legacy::other() + legacy::uu(); }
