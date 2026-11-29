#include "app.h"
constexpr int use_service() {
  legacy::Status st = legacy::ok(4);
  legacy::Service svc{st};
  return svc.run(6);
}
static_assert(use_service() == 10);
