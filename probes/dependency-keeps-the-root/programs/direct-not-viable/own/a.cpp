#include "d.h"
#include "a.h"
struct Out { int n = 0; };
template <class T> Out &operator<<(Out &o, const T &t) { o.n += t.v; return o; }
int main() { Out o; o << legacy::Info{3}; return o.n; }
