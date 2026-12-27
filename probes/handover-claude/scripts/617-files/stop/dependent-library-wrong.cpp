#define NS legacy
#define STR_(x) #x
#define STR(x) STR_(x)
#pragma comment(lib, STR(NS))
extern "C" int v();
namespace NS { inline int f() { return v(); } }
int main() { return legacy::f(); }
