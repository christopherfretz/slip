#include "lib.h"
namespace legacy { namespace proj {
int use() { CHK(c); (void)c; return 0; }   // macro body names Chk unqualified; found only via the enclosing namespace
} }
int main() { return legacy::proj::use(); }
