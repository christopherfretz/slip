constexpr int f(double d){ return 0/(d-4)==1?4:3; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
