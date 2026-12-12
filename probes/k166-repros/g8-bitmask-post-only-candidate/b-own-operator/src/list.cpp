#include "fs.h"
namespace legacy { namespace sys { namespace fs {
unsigned mode() { return unsigned(r | w); }
} } }
int main() { return legacy::sys::fs::mode() == 3 ? 0 : 1; }
