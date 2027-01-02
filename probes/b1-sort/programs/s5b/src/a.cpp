#include <boost/sort/parallel_stable_sort/parallel_stable_sort.hpp>
namespace legacy { inline int one() { return 1; } }
int main() { return legacy::one() - 1; }
