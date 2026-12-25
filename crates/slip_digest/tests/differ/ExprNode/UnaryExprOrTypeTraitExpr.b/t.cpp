#include "side.h"
// §7 ExprNode `UnaryExprOrTypeTraitExpr.b` (WP-802): the alignment an `alignof` keeps of an enumeration that is defined later with another one.
enum E : int;
#ifdef B
enum __attribute__((aligned(16))) E : int {};
#endif
int v = alignof(E);
#ifndef B
enum __attribute__((aligned(16))) E : int {};
#endif
