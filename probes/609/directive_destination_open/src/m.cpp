namespace acme { struct Z; }
struct E {};
namespace fb { template <class T> bool operator==(const T &, const T &) { return false; } }
namespace legacy { bool operator==(const E &, const E &) { return true; } int s(); }
using namespace fb;
using namespace legacy;
struct L { E e; bool operator==(const L &) const = default; };
int main() { return L{} == L{} ? 7 : 50; }
