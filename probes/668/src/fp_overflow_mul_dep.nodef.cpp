template<class T> struct X{ static const int m=sizeof(T)*1e308>1?3:4; };
int main(){ return 30+int(X<int>::m); }
