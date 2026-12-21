namespace acme { int f(int x){return x;} }
namespace legacy { int f(long x){return x;} }
#define FUN ::legacy::f
int main(){return FUN(0);}
namespace legacy { struct S {}; int other(S) { return 1; } }
