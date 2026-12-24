template <int N> struct Cell { static inline int __attribute__((section("zork"), used)) v = N; };
template <int N> int touch() { return Cell<N>::v; }
#ifdef SWAP
int a = touch<50>() + touch<7>();
#else
int a = touch<7>() + touch<50>();
#endif
extern "C" int __start_zork[];
int main() { return __start_zork[0]; }
