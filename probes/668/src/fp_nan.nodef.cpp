template<class T> struct X{ static const int m=0.0/(int(sizeof(T))-4)==1?4:3; };
int main(){ return 30+int(X<int>::m); }
