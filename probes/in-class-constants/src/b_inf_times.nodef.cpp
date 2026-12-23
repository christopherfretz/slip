template<class T> struct X{ static const int m=__builtin_inf()*sizeof(T)>1?3:4; };
int main(){ return 30+int(X<int>::m); }
