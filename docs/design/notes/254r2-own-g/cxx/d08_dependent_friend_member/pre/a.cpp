#include "api.h"
#include "gen/f.h"
namespace legacy { int mv() { return 2; } }
int main() { return legacy::kf(1) + legacy::mv(); }
