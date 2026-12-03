#include "gen/f.h"
namespace legacy { int fr(int x) { return x; } }
namespace acme { int mv() { return 2; } }
int main() { return legacy::fr(1) + acme::mv(); }
