// A cast to a pointer to an array of variable length.
template <class T> T *f(void *p, unsigned long n) { return *static_cast<T (*)[n]>(p); }
int main() {}
