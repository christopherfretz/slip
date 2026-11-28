struct Box {
  int val;
  Box(int x, int y) : val(x + y) {}
  int method(int k) const { return val + k; }
  int implicit_member() const { return val; }
  const Box* self_ptr() const { return this; }
};

int helper(int a, int b);

void expressions(int a, int b, bool cond, double d, int* p, int arr[4], Box box) {
  int v_call = helper(a, b);
  int v_mcall = box.method(1);
  int v_member = box.val;
  Box v_ctor = Box(a, b);
  int v_unary = -a;
  bool v_not = !cond;
  int* v_addr = &a;
  int v_deref = *p;
  int v_bin = a + b;
  a = b;
  a += 1;
  int v_cond = cond ? a : b;
  int v_cast = static_cast<int>(d);
  int v_sub = arr[a];
  int v_paren = (a + b);
  int v_braced[2] = {a, b};
  int* v_new = new int(5);
  delete v_new;
  unsigned long v_sz = sizeof(a);
  auto v_lam = [y = a](int z) { return y + z; };
  if (cond) throw a;
}
