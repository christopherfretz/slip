#include "dep/u.h"
namespace legacy { int g() { return 0; } }
int main() { return 4 + lib::r(); }
