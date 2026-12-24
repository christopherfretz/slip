namespace { template <class T> int leaf(T) { return 1; } }
template <class T> static int sleaf(T) { return 1; }
template <class T> auto probe(T t) { return leaf(t) + sleaf(t); }
#ifdef INST
int z = sizeof(probe(1));
#endif
int main() { return 0; }
