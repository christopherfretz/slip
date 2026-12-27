#include "dep.h"
namespace old { struct Arg { int v = 0; void print() const; };
inline int hash_value(const Arg &a) { return a.v; }
void show(const Arg &a) { if (false) a.print(); }
int hashed() { Arg a; a.v = 1; return gen::get(a); } }
int main() { return old::hashed(); }
