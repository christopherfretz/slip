#ifdef FROM_CFG
#error a default configuration file was read
#endif
#ifdef INJECTED
#error flags were injected
#endif
extern "C" int f(void);
int main() { return f(); }
