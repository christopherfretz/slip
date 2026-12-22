int f() {
  union { int a; float b; };
  a = 1;
  return a + 1;
}
