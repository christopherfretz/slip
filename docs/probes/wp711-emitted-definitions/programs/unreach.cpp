template <class T> int leaf(T) { static int __attribute__((section("zork"))) cell = 1; return cell; }
template <class T> auto probe(T t) { return leaf(t); }
static int sfun() { return 1; }
static int svar = 3;
#ifdef INST
int z = sizeof(probe(1));
#endif
extern "C" __attribute__((weak)) char __start_zork[], __stop_zork[];
int main() { return (__start_zork && __stop_zork != __start_zork) ? 50 : 7; }
