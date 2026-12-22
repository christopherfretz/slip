struct S { int m; operator int() const; int& ref(); };
enum E { e0 };
void take(...);
int& ri();
void use(int& r, const int c, S s, const S& cs, int* p) {
  take(r, c, s.m, cs.m, ri(), s.ref(), *p, p, &r, (r), 1, "ab", e0, r = 2, nullptr);
}
void conv(long);
void by_int(int);
void by_ref(const long&);
void more(S s, char ch, int arr[3]) {
  conv(1);
  conv(ch);
  by_int(s);
  by_ref(1);
  take([] { return 1; }(), use, arr);
}
