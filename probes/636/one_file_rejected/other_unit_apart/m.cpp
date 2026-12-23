#include "k.h"
namespace legacy { int z() { return 0; } }
int main() { return 3 + legacy::k() + legacy::z(); }
