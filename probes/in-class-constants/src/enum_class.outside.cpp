enum class K{ k0,k1,k2,k3 };
template<class T> struct X{ static const K m; };
template<class T> const K X<T>::m=sizeof(T)==4?K::k3:K::k2;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
