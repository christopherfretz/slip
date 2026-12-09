// A paste operand. EDGE: the written name's first/last token is joined: a
// different identifier is made (here: ill-formed). INTERIOR: the name is inside
// the argument, away from the pasted edge: its tokens pass through unjoined.
namespace L { int v = 1; int k_L = 5; }
using namespace L;
#define COUNT(x) int x##_n = x;
#define TAIL(x) int t = k_##x;
#if defined(EDGE_EDITED)
COUNT(::L::v)                 // int ::L::v_n = ::L::v;   ill-formed
#elif defined(EDGE)
COUNT(v)                      // int v_n = v;
#elif defined(INTERIOR_EDITED)
TAIL(L + ::L::v)              // int t = k_L + ::L::v;    `L` is the pasted edge, the name is not
#else
TAIL(L + v)
#endif
int main() { return 0; }
