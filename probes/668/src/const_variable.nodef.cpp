const int g=3;
template<class T> struct X{ static const int m=g+sizeof(T)-4; };
int main(){ return 30+int(X<int>::m); }
