constexpr int f(int n){ int a[2]={1,2}; return a[n]*0+3; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
