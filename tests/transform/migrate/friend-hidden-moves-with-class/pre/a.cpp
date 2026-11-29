namespace legacy {
class Box {
  int secret = 6;
  friend constexpr int peek(Box b) { return b.secret; }
};
}
static_assert(peek(legacy::Box{}) == 6);
