#define STR(x) #x
#define XSTR(x) STR(x)
#define NAME own.h
#include XSTR(NAME)
namespace dep_ns { void take(int); }
