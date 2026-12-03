#include "gen/x.h"
namespace legacy { int h2() { return 1; } }
namespace acme { int mv() { return 2; } }
int main() { return legacy::h2() + acme::mv(); }
