// As CallGraph.h after the rename of `CallGraph` alone. `Node` moves, the run publishes, and the library has that function already.
#include "dep.h"
#include "res.h"
int legacy::Node::print() const { return 0; }
int main() { legacy::Graph_legacy g; return g.n.print(); }
