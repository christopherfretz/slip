#include "gen/g.h"
namespace acme { int fr(int) { return legacy::G().secret; } int mv() { return 2; } }
int main() { return acme::fr(1) + acme::mv(); }
