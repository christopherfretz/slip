#include "d.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
int main() { return 7; }
