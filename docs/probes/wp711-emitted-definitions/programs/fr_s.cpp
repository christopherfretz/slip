int k();
template <class T> struct Set { friend int k() __attribute__((section("zork"))); };
#ifdef INST
Set<int> s;
#endif
int k() { return 50; }
extern "C" __attribute__((weak)) char __start_zork[], __stop_zork[];
int main() { return (__start_zork && __stop_zork != __start_zork) ? 50 : 7; }
