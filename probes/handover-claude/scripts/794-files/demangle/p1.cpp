// Two objects, one demangled text. The image changes which one f() returns the address of.
namespace legacy { struct S { int v; }; }
int *f(int k) {
  if (k) { static legacy::S s{7}; return &s.v; }
  { static legacy::S s{50}; return &s.v; }
}
