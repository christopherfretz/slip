#include <boost/sort/sort.hpp>
namespace legacy { inline int one() { return 1; } }
int other() { return legacy::one() - 1; }
