#include "h.h"
int f() { legacy::V<int> v; v.push(1); legacy::S s; int x; s.as(x); legacy::P p{1}; return x + p.q; }
