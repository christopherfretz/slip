#pragma once
namespace mason { struct Nowhere; struct Dep { int k() const { return 50; } }; }
struct Dep { int k() const { return 7; } };
