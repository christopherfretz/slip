#include "cmp.h"
#include <boost/sort/sort.hpp>

namespace legacy::proj {
bool Cmp::isEqual(const char* a, const char* b) { return std::strcmp(a, b) == 0; }
}

int main() { return legacy::proj::Cmp::isEqual("a", "a") ? 0 : 1; }
