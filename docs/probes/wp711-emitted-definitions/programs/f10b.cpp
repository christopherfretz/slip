template <class U> int ask() { extern int hook(int); return hook(0); }
inline int before() { return ask<int>(); }
template <class T> struct Set { friend int hook(int) { return 50; } };
#ifdef INST
int z = sizeof(Set<int>);
#endif
int main() { return before(); }
