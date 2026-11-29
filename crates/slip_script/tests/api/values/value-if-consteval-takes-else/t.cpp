// std: c++23
void sink(int);

constexpr int branch() {
  if consteval {
    return 1;
  } else {
    return 2;
  }
}

constexpr int not_ce() {
  if !consteval {
    return 20;
  } else {
    return 10;
  }
}

void f() {
  sink(branch());
  sink(not_ce());
}
