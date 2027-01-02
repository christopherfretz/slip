#include "mock.h"
namespace legacy::proj { int get(const Mock& m) { return m.k; } }
int c_main() { legacy::proj::Mock m; acme::lib::Shape l; return legacy::proj::get(m) + l.n - 3; }
