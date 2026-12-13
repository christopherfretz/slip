#include "a.h"
namespace legacy {
bool cl::expand(int a, int b) { return a == b; }
}
int main() { return legacy::cl::expand(1, 2); }
