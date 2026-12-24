template <class T> auto g(T) { extern int kv __asm__("hookv"); return 0; }
#ifdef INST
int use = g(1);
#endif
int kv = 50;
extern "C" __attribute__((weak)) int hookv;
int main() { return &hookv ? hookv : 7; }
