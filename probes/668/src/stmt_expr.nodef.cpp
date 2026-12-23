template<class T> struct X{ static const int m=({ int q=sizeof(T); q-1; }); };
int main(){ return 30+int(X<int>::m); }
