constexpr int f(int n){ int r=0; return __builtin_mul_overflow(n,2147483647,&r)?3:4; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
