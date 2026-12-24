#include "dep/t.h"
namespace legacy { inline bool operator!=(other::It a, other::It b) { return a.p != b.p; } }
int main() { return legacy::Sum<other::R>::of(other::R()); }
