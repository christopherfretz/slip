constexpr int f(int n){ if(n==4) __builtin_unreachable(); return 3; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
