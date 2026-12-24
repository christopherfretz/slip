inline int g() { extern int k() __asm__("hook"); return 0; }
int k() { return 50; }
extern "C" __attribute__((weak)) int hook();
int main() { return hook ? hook() : 7; }
