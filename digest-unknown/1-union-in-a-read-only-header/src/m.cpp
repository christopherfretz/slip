#include "dep/u.h"
namespace legacy { int g() { return 0; } }
int main() { lib::i = 4; return lib::i; }
