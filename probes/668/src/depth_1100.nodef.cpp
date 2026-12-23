constexpr int f(int n){ return n==1?3:f(n-1); }
template<class T> struct X{ static const int m=f(sizeof(T)/4*1100); };
int main(){ return 30+int(X<int>::m); }
