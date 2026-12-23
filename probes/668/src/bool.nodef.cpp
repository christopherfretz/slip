template<class T> struct X{ static const bool m=sizeof(T)==4; };
int main(){ return 30+int(X<int>::m); }
