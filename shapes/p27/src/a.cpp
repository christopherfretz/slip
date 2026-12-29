#include "lib.h"
#include <source_location>
#include <cstring>
// C++20: source_location::current() also records the enclosing function's name as a string constant.
namespace legacy::proj {
struct Fixture { Fixture() { dir = std::source_location::current().file_name(); } const char* dir; };
}
int main() { legacy::proj::Fixture f; return std::strlen(f.dir) > 0 ? 0 : 1; }
