namespace legacy {
int c(int v = 7) { return v; }
int g() {
  int c(int = 5);
  return legacy::c();
}
}
int main() { return legacy::g(); }
