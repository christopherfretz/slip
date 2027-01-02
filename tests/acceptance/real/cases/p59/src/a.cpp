#include <boost/sort/sort.hpp>

namespace legacy::proj {
int f() { return 1; }
}

int main() { return legacy::proj::f() - 1; }
