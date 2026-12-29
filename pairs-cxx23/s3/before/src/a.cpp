#include "lib.h"
int report(const char* text, bool ok) { return ok ? 0 : text[0]; }
namespace legacy { namespace proj { int run() { return EXPECT_OK(vend::OK); } } }
int main() { return legacy::proj::run(); }
