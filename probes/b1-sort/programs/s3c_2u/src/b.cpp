#include <vector>
#include <boost/sort/sort.hpp>
namespace legacy {
inline int one() { return 1; }
inline void s(std::vector<int> &v) { boost::sort::pdqsort(v.begin(), v.end()); }
}
int other() { std::vector<int> v{2, 1}; legacy::s(v); return v[0] - legacy::one(); }
