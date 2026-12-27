template <class T> int h(T t) { char b[99] = {}; T n = 1; auto p = (int (*)[n])b; return sizeof(*p); }
int main() { return h(1); }
