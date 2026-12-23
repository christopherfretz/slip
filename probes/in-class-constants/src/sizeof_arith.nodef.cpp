template<class T> struct X{ static const unsigned long m=sizeof(T)*2-1; };
int main(){ return 30+int(X<int>::m); }
