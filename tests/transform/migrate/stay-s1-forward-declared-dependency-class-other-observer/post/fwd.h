#pragma once
namespace legacy {
struct DepClass;
} namespace acme {
struct OwnedClass {
  legacy::DepClass *p;
};
}
