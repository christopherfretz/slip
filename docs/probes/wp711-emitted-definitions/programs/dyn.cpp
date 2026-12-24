int n = 7;
inline int note() { n = 50; return 0; }
template <class T> struct Tr { static int r; };
template <class T> int Tr<T>::r = note();
template <class T> auto probe() { return (void)&Tr<T>::r, 1; }
#ifdef INST
int z = sizeof(probe<int>());
#endif
int main() { return n; }
