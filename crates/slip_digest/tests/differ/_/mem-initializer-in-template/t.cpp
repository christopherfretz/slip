#include "side.h"
// A constructor defined in a class template: its mem-initializers are Kiln's pattern record (`TemplateTables::pattern_mem_inits`, Kiln WP-3026), digested since WP-214 (spec/landed/digest/WP-214.md).
template<int N> struct Bq { Bq(); Bq(int); };
int f(int);
#ifdef B
long f(long);
#endif
template<class T> struct S { int m;
#ifdef B
  S() : m(2) { }
#else
  S() : m(1) { }
#endif
};
