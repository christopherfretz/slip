#pragma once
// Owned header: forward-declares the read-only class into its read-only namespace, so after the move part of
// instr::shared (this declaration) is in acme and the rest stays in legacy.
namespace legacy::proj {
namespace instr::shared { class Info; }
namespace mon { struct Device { int send(const instr::shared::Info* i); }; }
}
