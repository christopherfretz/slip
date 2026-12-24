inline int g() { extern int kv __asm__("hookv"); return 0; }
int kv = 50;
extern "C" __attribute__((weak)) int hookv;
int main() { return &hookv ? hookv : 7; }
