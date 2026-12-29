#include "lib.h"
int report(const char* text, bool ok) { return ok ? 0 : text[0]; }
namespace acme { namespace proj { int run() { return EXPECT_OK(::legacy::vend::OK); } } }
int main() { return acme::proj::run(); }
