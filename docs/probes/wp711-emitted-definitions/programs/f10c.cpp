int hook(int);
inline int before() { return hook(0); }
template <class T> struct Set { friend int hook(int) { return 50; } };
#ifdef INST
int z = sizeof(Set<int>);
#endif
int main() { return before(); }
