inline int n = 7;
int probe();
template <class T> struct K { friend int probe() __attribute__((constructor)); };
int touch(...);
namespace acme { int touch(const K<int> &); }
