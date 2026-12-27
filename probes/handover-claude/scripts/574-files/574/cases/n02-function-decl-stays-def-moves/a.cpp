#include "dep/dep.h"
namespace legacy { int e(int = DEPK()); }
int main() { return legacy::e(); }
