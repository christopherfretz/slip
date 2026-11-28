// R5 records a destination set only for the declared relocation's destination (acme).
// legacy::sub moves to acme::sub, which a dependency already opens: its names are not in any
// recorded set, and an unqualified call in moved code now finds the dependency's function.
int log(double) { return 1; }                                   // global, stays
namespace acme { namespace sub { int log(int) { return 2; } } }  // dependency, pre-existing
#ifdef POST
namespace acme { namespace sub { int g() { return log(1.5); } } }   // `log` kept: acme has no `log`
#else
namespace legacy { namespace sub { int g() { return log(1.5); } } }
#endif
