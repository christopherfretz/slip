#include "gen/f.h"
namespace legacy { int fr(int x) { return x; } int mv() { return 2; } }
int main() { return legacy::fr(1) + legacy::mv(); }
