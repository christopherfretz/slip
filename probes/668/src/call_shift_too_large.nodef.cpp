constexpr int f(int n){ return (1<<n)*0+3; }
template<class T> struct X{ static const int m=f(sizeof(T)*8); };
int main(){ return 30+int(X<int>::m); }
