#define PUSH_H _Pragma("GCC visibility push(hidden)")
#define POP _Pragma("GCC visibility pop")
PUSH_H namespace legacy { int f() { return 1; } } POP
int u() { return legacy::f(); }
