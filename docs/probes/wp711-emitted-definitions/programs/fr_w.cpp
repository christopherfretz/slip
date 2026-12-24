int k();
template <class T> struct Set { friend int k() __attribute__((weak)); };
#ifdef INST
Set<int> s;
#endif
int k() { return 50; }
int main() { return 0; }
