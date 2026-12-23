constexpr int f(double d){ return int(d*1e10)==5?4:3; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
