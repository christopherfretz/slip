template <class U> int ask() { extern int hook(int); return hook(0); }
inline int before() { return ask<int>(); }
template <class T> struct Set { friend int hook(int) { return 50; } };
namespace acme { template <class T> auto probe(T, long) -> decltype(sizeof(Set<T>)) { return 50; } }
namespace legacy {
  struct S {};
  template <class T> inline int probe(T, int) { return 7; }
  inline int e() { return probe(S(), 0); }
}
int z = legacy::e();
int main() { return before(); }
