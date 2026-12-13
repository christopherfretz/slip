namespace legacy { struct Anchor {}; }
namespace legacy { struct Big {}; bool operator==(unsigned, Big const &); }
using namespace legacy;
template<class T> bool fits(T n) { return n == static_cast<unsigned>(n); }
int tail;
