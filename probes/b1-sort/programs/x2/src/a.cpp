#include "table.h"
static constexpr const unsigned int tmsb[256] = {0, 1, 2, 2};
static inline unsigned int bits(unsigned int n) { return tmsb[n & 255]; }
namespace legacy { inline int one() { return 1; } }
int main() { return legacy::one() - 1; }
