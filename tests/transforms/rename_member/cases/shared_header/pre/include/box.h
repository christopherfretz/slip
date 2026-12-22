#pragma once
namespace lib {
class box {
 public:
  box(int w, int h) : w_(w), h_(h) {}
  int area() const;
  int volume(int d) const { return area() * d; }

 private:
  int w_, h_;
};
}  // namespace lib
