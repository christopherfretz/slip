int d(int);
#define X 1
#define SAVE _Pragma("push_macro(\"X\")")
#define RESTORE _Pragma("pop_macro(\"X\")")
#define NEXT __COUNTER__
int a = d(SAVE 2);
int b = d(NEXT + 0);
int c = d(5 + 0);
#undef X
#define X 3
RESTORE
int w = X + __COUNTER__;
