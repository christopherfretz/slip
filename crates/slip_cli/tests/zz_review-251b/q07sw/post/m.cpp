int *p0 = new int;
#include <new>
#include <compare>
#include <initializer_list>
namespace acme { int mine(std::initializer_list<int> l) { return (int)l.size(); } }
using namespace std;
struct alignas(64) B { int x; };
B *mk() { return new B; }
bool lt(int a, int b) { return (a <=> b) < 0; }
int u() { return acme::mine({1, 2}); }
