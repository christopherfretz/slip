struct O { O(int, int = 0); O(const O &); };
O a{1};
O b(1, 2);
struct M { O m; M() : m(3) {} };
O *p = new (O)(4);
O c = O(5);
