#include "d.h"
namespace legacy { auto [x, y] = dep::P{3, 4}; }
int main() { return legacy::x + legacy::y; }
