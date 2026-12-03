#include "gen/f.h"
namespace acme { int fr(int x) { return x; } int mv() { return 2; } }
int main() { return acme::fr(1) + acme::mv(); }
