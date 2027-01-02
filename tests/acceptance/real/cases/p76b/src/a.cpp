// p76b: p76 without the unnamed namespace: the macro only specializes a member of a read-only template
// for a class of legacy::proj, in an opening of legacy::lib that it writes.
#include <lib.h>
namespace legacy::proj { struct Tag {}; }
MAKE_PROBE(legacy::proj::Tag)
int main() { return legacy::lib::Clock<legacy::proj::Tag>::probe().n; }
