template <class U> int probe(U, int);
template <class T> struct K { template <class U> friend int probe(U, int = 1) { return 1; } };
int touch(...);
namespace acme { int touch(const K<int> &); }
