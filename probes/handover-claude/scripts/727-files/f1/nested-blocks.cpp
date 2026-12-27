extern "C" int printf(const char*, ...);
#define P(x) printf("%d ", (int)(x))
namespace a { int pick(int,int b=11){return b;}
void t(){ int pick(int,int=12); P(pick(0)); { int pick(int,int=13); P(pick(0)); P(a::pick(0)); } P(pick(0)); } }
int main(){a::t();}
