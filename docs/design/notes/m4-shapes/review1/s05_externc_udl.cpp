// extern "C" and a literal operator inside the old root. A read-only header also declares the C
// function in legacy (S1: it stays); the owned block that redeclares it is wrapped. The literal
// operator moves; the staying file's directive is retargeted (U1), and 5_m keeps its callee.
namespace legacy { extern "C" int c_fn(int); }                       // read-only header
#ifdef POST
namespace acme { struct M { unsigned long long v; };
  namespace literals { constexpr M operator""_m(unsigned long long v) { return {v}; } } }
namespace legacy { extern "C" int c_fn(int); }                       // the wrapped stayer
using namespace acme::literals;                                      // retargeted
static_assert((5_m).v == 5);
inline int k() { return legacy::c_fn(1); }
#else
namespace legacy { struct M { unsigned long long v; };
  extern "C" int c_fn(int);
  namespace literals { constexpr M operator""_m(unsigned long long v) { return {v}; } } }
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() { return legacy::c_fn(1); }
#endif
extern "C" int c_fn(int x) { return x; }   // the same entity, at global scope
int main() { return k() - 1; }
