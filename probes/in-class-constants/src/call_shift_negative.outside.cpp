constexpr int f(int n){ return 5+(n<<1); }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(-int(sizeof(T)/4));
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
