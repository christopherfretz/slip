template<class T> struct N{ static constexpr int g(){ return sizeof(T); } };
template<class T> struct X{ static const int m=N<T>::g(); };
int main(){ return 30+int(X<int>::m); }
