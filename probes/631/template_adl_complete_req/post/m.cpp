#include "d.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
struct F { };
int main() { return Sz<F>::v; }
