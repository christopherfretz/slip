#include "add.h"
int main() {
  legacy::Opts opts;
  legacy::Builder builder;
  legacy::add(opts, builder);
  legacy::add(opts, builder);
  return builder.sum & 127;
}
