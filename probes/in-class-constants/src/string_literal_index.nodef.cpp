template<class T> struct X{ static const int m="abc"[sizeof(T)-4]-94; };
int main(){ return 30+int(X<int>::m); }
