struct A {
  virtual void f();
  virtual A* covariant();
  virtual void o(int);
  virtual void o(long);
  void hidden();
  virtual ~A();
};
struct B : A {
  void f() override;
  B* covariant() override;
  void o(int);
  void hidden();
};
struct C : B {
  void f() final;
};
void B::f() {}
struct I1 { virtual void z(); };
struct I2 { virtual void z(); };
struct J : I1, I2 { void z(); };
struct K { void f(); };
