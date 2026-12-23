enum class K{ k0,k1,k2,k3 };
template<class T> struct X{ static const K m=sizeof(T)==4?K::k3:K::k2; };
int main(){ return 30+int(X<int>::m); }
