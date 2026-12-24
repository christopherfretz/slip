template <class T> struct Set { friend int k() __asm__("hook"); };
#ifdef INST
Set<int> s;
#endif
int k() { return 50; }
extern "C" __attribute__((weak)) int hook();
int main() { return hook ? hook() : 7; }
