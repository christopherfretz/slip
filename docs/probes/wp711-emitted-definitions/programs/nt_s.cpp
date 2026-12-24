inline int g() { extern int k() __attribute__((section("zork"))); return 0; }
int k() { return 50; }
extern "C" __attribute__((weak)) char __start_zork[], __stop_zork[];
int main() { return (__start_zork && __stop_zork != __start_zork) ? 50 : 7; }
