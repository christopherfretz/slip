// p76: a read-only macro, called at file scope, opens legacy::lib (read-only), explicitly specializes a
// member of a read-only template for a class of legacy::proj, and specializes a class template of an unnamed
// namespace for it.
#include <lib.h>
namespace legacy::proj { struct Tag {}; }
MAKE_PROBE(legacy::proj::Tag)
int main() { return legacy::lib::Clock<legacy::proj::Tag>::probe().n; }
