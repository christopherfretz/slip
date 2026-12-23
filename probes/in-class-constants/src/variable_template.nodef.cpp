template<class T> constexpr int vt=sizeof(T);
template<class T> struct X{ static const int m=vt<T>; };
int main(){ return 30+int(X<int>::m); }
