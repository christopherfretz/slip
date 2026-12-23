template<class T> struct X{ static const int m=int((__int128(sizeof(T))<<70)>>70)-1; };
int main(){ return 30+int(X<int>::m); }
