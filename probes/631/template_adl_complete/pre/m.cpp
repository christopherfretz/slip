#include "d.h"
namespace legacy { struct E { int v; }; }
static_assert(!C<legacy::E>);
struct F { };
int main() { return Is<F>::v; }
