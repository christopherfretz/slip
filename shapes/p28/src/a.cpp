#include "lib.h"
namespace legacy::proj {
void boom() { throw vend::Missing(); }
int run() { CHECK_THROWS_AS(boom(), vend::Missing); return 0; }   // vend::Missing is stringized
}
int main() { return legacy::proj::run(); }
