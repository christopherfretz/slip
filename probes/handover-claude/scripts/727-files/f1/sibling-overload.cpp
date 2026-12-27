extern "C" int printf(const char*, ...);
#define P(x) printf("%d ", (int)(x))
namespace a { int pick(int,int b){return b;} int pick(long){return 50;}
void t(){ { int pick(int,int=12); P(pick(0)); } { int pick(int,int); int pick(long); P(pick(0)); } } }
int main(){a::t();}
