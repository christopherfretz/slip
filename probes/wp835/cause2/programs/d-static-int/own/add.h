#pragma once
namespace legacy {
struct Opts {
  bool ms = false;
};
struct Builder {
  int sum = 0;
  void define(const char *name);
};
namespace targets {
void add(const legacy::Opts &opts, legacy::Builder &builder);
}
}
