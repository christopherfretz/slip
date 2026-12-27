struct S { int m; void nc(); void c() const; int operator[](int); S& operator+=(int); S& operator=(const S&) = default; static void st(); operator int() const; };
struct P2 { S* operator->(); S& operator*(); };
void r(int&); void cr(const int&); void bv(int); void rr(int&&); void sv(S); void scr(const S&);
void cp(const char*); void ap(int*); void el(...);
bool operator==(const S&, const S&); S operator+(S, const S&);
int i, arr[3]; volatile int vi; S s; const S cs{}; P2 sp;
int g;
void access() {
  bv(i);
  cr(i);
  r(i);
  rr((int&&)i);
  sv(s);
  scr(s);
  i = 1;
  i += 1;
  ++i; i--;
  int* p = &i;
  ap(arr);
  int& br = i; const int& bcr = i;
  br += 2;
  br = 3;
  s.nc(); s.c(); cs.c();
  s.m = 1;
  (void)s.m;
  s[i]; s += i;
  s == cs;
  s + s;
  sp->nc();
  s = cs;
  i; vi; (void)vi;
  i, 1;
  (void)sizeof(i); (void)noexcept(i); decltype(i) d1; decltype((i)) d2 = i;
  el(i, s.m);
  if (i) {}
  (i) = 4;
  (g ? i : g) = 5;
  int cp2 = i; S cs2 = s; auto x = i;
  bv(s);
  s.st();
  arr[1] = 2;
  i = i + 1;
  __typeof__(i) ty;
}
int ret() { return i; }
int& retr() { return i; }
