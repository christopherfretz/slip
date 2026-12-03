#include <initializer_list>
namespace std { int mine(std::initializer_list<int> l) { return (int)l.size(); } }
using namespace std;
int u() { return mine({1, 2}); }
