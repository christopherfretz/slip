// R6b and `stays`: free begin/end for a dependency's range are owned, and move with the code.
// Range-for finds them by ADL only (associated namespace legacy, which stays): not found after.
namespace legacy { struct DepRange { int a[2]; }; }                       // dependency
#ifdef POST
namespace acme { inline int *begin(legacy::DepRange &r) { return r.a; } inline int *end(legacy::DepRange &r) { return r.a + 2; }
                 int sum(legacy::DepRange &r) { int s = 0; for (int x : r) s += x; return s; } }
#else
namespace legacy { inline int *begin(DepRange &r) { return r.a; } inline int *end(DepRange &r) { return r.a + 2; }
                   int sum(DepRange &r) { int s = 0; for (int x : r) s += x; return s; } }
#endif
