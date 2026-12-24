inline int n = 7;
template <class T> struct Q { friend int probe(Q); int v; };
template <class T> struct K {
  template <class U> static auto go() {
    extern __attribute__((const)) int probe(Q<int>);
    return 1;
  }
  char c[sizeof(go<T>())];
};
int touch(...);
namespace acme { int touch(const K<int> &); }
