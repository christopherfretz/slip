#include "table.h"
#include <boost/sort/sort.hpp>
namespace legacy { inline int one() { return 1; } }
int main() { return legacy::one() - 1; }
