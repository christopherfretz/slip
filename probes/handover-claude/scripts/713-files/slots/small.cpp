namespace legacy { extern int v0, v1, v2, v3, v4, v5, v6, v7, v8; }
void use(int *);
bool more();
void f() {
  if (more()) { use(&legacy::v0); use(&legacy::v1); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4); use(&legacy::v5); use(&legacy::v6); use(&legacy::v7); use(&legacy::v8); }
  use(&legacy::v0); use(&legacy::v1); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4); use(&legacy::v5); use(&legacy::v6); use(&legacy::v7); use(&legacy::v8);
}
