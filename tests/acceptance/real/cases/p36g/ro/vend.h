// read-only: a namespace that stays in legacy, with one name that is an object-like macro
#pragma once
namespace legacy::vend {
enum Id { real_id = 1, other_id = 2 };
}
#define ALIAS_ID other_id
