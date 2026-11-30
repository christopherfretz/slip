#include "side.h"
// WP-214 fix round 1 (review N1, the mutant, operands::written_type): a non-dependent decltype as the mem-initializer-id whose call side B binds to another overload with the same return type: the canonical type is P on both sides; the operand unit holds the call (parity with wp214-fr1-decltype-operand-base).
struct P { P(); P(int); };
P h(long);
#ifdef B
P h(int);
#endif
template<class T> struct S : P { S() : decltype(h(1))(1) {} };
