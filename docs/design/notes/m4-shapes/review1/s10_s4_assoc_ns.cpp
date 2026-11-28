// S4 and R6b(i) use "same side as an associated class", not "in an associated namespace".
// legacy::operator<<(Stream&, const sub::Mine&): Stream stays (dependency), Mine (in legacy::sub)
// moves. S4: a stayer and a mover in the set -> "either side finds it", it moves (to acme).
// A staying caller in legacy found it by ordinary lookup. R6b(i): E and the operand Mine are on
// the same side -> kept. Post-image: ADL looks in legacy (Stream) and acme::sub (Mine); acme is
// associated with neither, and ordinary lookup from legacy no longer sees it: no viable <<.
namespace legacy { struct Stream { int n = 0; }; }                               // dependency
#ifdef POST
namespace acme { namespace sub { struct Mine {}; }
  inline legacy::Stream &operator<<(legacy::Stream &s, const sub::Mine &) { ++s.n; return s; } }
namespace legacy { inline int caller() { Stream s; acme::sub::Mine m; s << m; return s.n; } }  // pinned
#else
namespace legacy { namespace sub { struct Mine {}; }
  inline Stream &operator<<(Stream &s, const sub::Mine &) { ++s.n; return s; }
  inline int caller() { Stream s; sub::Mine m; s << m; return s.n; } }
#endif
int main() { return legacy::caller() - 1; }
