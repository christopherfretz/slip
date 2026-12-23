template<class T> struct N{ static constexpr double v=sizeof(T)*0.8; };
template<class T> struct X{ static const int m=int(N<T>::v); };
int main(){ return 30+int(X<int>::m); }
