struct X{ static const int m=int((__int128(sizeof(int))<<70)>>70)-1; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
