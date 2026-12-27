template <class T> int h(T) { int n = 1; int a[n]; auto p = &a; auto q = p; return sizeof(*q); }
int main() { return h(1); }
