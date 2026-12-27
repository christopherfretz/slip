#include "default-arg-nondependent.h"
namespace legacy { struct E { int v; }; }
constexpr int x = sizeof(touch(legacy::E{}));
int main() { return 7; }
