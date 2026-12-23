template<class T> struct X{ static const int m=int(sizeof(T)*1e10)==5?4:3; };
int main(){ return 30+int(X<int>::m); }
