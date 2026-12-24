inline int __attribute__((section("zork"))) helper() { return 1; }
template <class T> struct Tr { static int r; };
template <class T> int Tr<T>::r = helper();
template <class T> auto probe() { return (void)&Tr<T>::r, 1; }
#ifdef INST
int z = sizeof(probe<int>());
#endif
extern "C" __attribute__((weak)) char __start_zork[], __stop_zork[];
int main() { return (__start_zork && __stop_zork != __start_zork) ? 50 : 7; }
