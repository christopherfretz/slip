#include <boost/sort/sort.hpp>
#include "table.h"
namespace legacy { inline int one() { return 1; } }
int main() { return legacy::one() - 1; }
