template <class T> auto g(T) { extern int kv __attribute__((section("zork"))); return 0; }
#ifdef INST
int use = g(1);
#endif
int kv = 50;
extern "C" __attribute__((weak)) char __start_zork[], __stop_zork[];
int main() { return (__start_zork && __stop_zork != __start_zork) ? 50 : 7; }
