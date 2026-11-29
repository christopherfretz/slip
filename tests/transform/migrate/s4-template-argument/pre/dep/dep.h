#pragma once
namespace other {
template <class T>
struct Box {
  T val;
};
}
namespace legacy {
struct Dep {
  int v;
};
}
