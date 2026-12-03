// F1 (WP-234 review): extern "C" declared in the old root by a dependency, called unqualified from moved code.
namespace legacy { extern "C" { inline int cf(int) { return 0; } } }   // dependency: read-only, keeps `legacy`
int cf(long) { return 2; }                                              // global C++ overload
namespace legacy { int g() { return cf(1); } }                          // owned: moves
int main() { return legacy::g(); }
