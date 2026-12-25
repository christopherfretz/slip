struct O { int a; int f(int); O(); O(int); O(int,int); int& operator[](int); int operator()(int); O operator+(const O&) const; operator int() const; O* operator->(); bool operator==(const O&) const; O& operator=(const O&); };
int g(int, int = 2); int h(const O&); int hv(O); template<class T> T id(T); void *operator new(decltype(sizeof 0), void*);
struct Agg { int x; int y; struct In { int p, q; } in; };
enum E { e0 };
void t(O o, O* p, int i, int* q, Agg ag, bool b) {
  i; ::t; o.a; p->a; o->a; g(1); g(1, 2); o.f(3); (g)(4); o(5); o[6]; q[7]; 8[q];
  -i; i++; !b; *q; &i; i + 1; i, 2; o + o; o == o; o != o; i = 3; i += 4; o = o;
  b ? i : 2; i ?: 3;
  (int)i; (void)0; static_cast<long>(i); O(1); O(1, 2); O{1, 2}; O(); Agg{1, 2, {3, 4}}; Agg{1, 2, 3, 4}; Agg{.x = 1, .y = 2};
  h(1); h({1}); h({1, 2}); h({o}); hv({o}); hv(o); h(O{o}); h({}); g({1}, {2});
  [i, &b, k = i + 1](int z) { return z + k; }; [=] { return i; }; [&, i] {}; []<class T>(T x) { return x; };
  new int(1); new int[i]; new O{1, 2}; new (q) int; delete q; delete[] q;
  sizeof i; sizeof(int); sizeof(i); alignof(int); noexcept(i); throw; 
  "s" "t"; 'c'; 1.5; nullptr; true; __func__;
  int v1 = 1; int v2(2); int v3{3}; O o1(1, 2); O o2{1, 2}; O o3 = 1; O o4 = {1, 2}; O o5; O o6 = O(1); int arr[g(1)+1]; int ar2[] = {1, 2}; const O& r = 1; Agg a2{1, 2, 3, 4}; auto l = [] {};
  id<int>(1); id<O>(o); static_cast<const O&>(o); reinterpret_cast<int*>(p); decltype(g(2)) dt; if (int c = i) {} ({ i; 2; }); 
  switch (O(2)) { } while (o) break;
}
struct M { int m; int n() { return m + this->m + n(); } };
