// F1 variant: the same C function is ALSO declared by an owned block that moves (one entity, two homes).
namespace legacy { extern "C" int cf(int); }                           // dependency: stays `legacy`
namespace legacy { extern "C" { inline int cf(int) { return 0; } } }   // owned declaration: moves to acme
int cf(long) { return 2; }
namespace legacy { int g() { return cf(1); } }                          // owned: moves
int main() { return legacy::g(); }
