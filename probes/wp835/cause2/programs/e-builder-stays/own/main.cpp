#include "add.h"
int main() {
  legacy::Opts opts;
  legacy::Builder builder;
  legacy::targets::add(opts, builder);
  legacy::targets::add(opts, builder);
  return builder.sum & 127;
}
