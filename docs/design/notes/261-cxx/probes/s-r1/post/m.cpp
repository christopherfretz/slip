#include <initializer_list>
namespace acme { int mine(std::initializer_list<int> l) { return (int)l.size(); } }
using namespace std;
using namespace acme;
int u() { return mine({1, 2}); }
