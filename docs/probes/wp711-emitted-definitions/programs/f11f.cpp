template <class T> auto g(T) { extern int k() __asm__("hook"); return 0; }
#ifdef INST
int use = g(1);
#endif
int k() { return 50; }
extern "C" __attribute__((weak)) int hook();
int main() { return hook ? hook() : 7; }
