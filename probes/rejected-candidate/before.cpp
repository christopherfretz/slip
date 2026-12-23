inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
int touch(...);
namespace acme { int touch(const K<int>&); }

namespace legacy { struct E { int v; }; }
static_assert(sizeof(touch(legacy::E{})) == 4);

int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return n; }
