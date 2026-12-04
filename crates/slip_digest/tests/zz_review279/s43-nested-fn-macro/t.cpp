#define STR(x) #x
#define XSTR(x) STR(x)
#define NAME m
#define LINK(n) _Pragma(XSTR(comment(lib, XSTR(n))))
LINK(NAME)
int f();
