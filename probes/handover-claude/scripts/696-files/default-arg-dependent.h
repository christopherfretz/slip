int probe(int, int);
template <class T> struct K { friend int probe(T, int = 1) { return 1; } };
int touch(...);
namespace acme { int touch(const K<int> &); }
