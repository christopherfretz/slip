template<class T> struct X{ static const int m=1.0/(int(sizeof(T))-4)>1?3:4; };
int main(){ return 30+int(X<int>::m); }
