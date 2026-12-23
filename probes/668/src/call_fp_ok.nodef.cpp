constexpr int f(double d){ return d*2.0>1.0?3:4; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
