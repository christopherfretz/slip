template <class U> int ask() { extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7; }
inline int before() { return ask<int>(); }
template <class T> struct Set { friend int hook(int) { return 50; } };
#ifdef INST
int z = sizeof(Set<int>);
#endif
int main() { return before(); }
