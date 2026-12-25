namespace lib {
int scale(int v) { return v * 3; }
int resize(long v) { return static_cast<int>(v); }
}  // namespace lib
int main() { return lib::scale(1) + lib::resize(2) == 5 ? 0 : 1; }
