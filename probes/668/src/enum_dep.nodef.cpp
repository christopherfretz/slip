template<class T> struct N{ enum{ v=sizeof(T) }; };
template<class T> struct X{ static const int m=N<T>::v; };
int main(){ return 30+int(X<int>::m); }
