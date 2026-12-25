#pragma once
namespace lib {
class box {
 public:
  box(int w, int h) : w_(w), h_(h) {}
  int surface() const;
  int volume(int d) const { return surface() * d; }

 private:
  int w_, h_;
};
}  // namespace lib
