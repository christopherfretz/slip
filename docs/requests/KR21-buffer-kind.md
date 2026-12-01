# KR21 — the kind of a buffer: a file, or one of Kiln's own

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. Low priority. Read at Kiln `fd3b10ed0` (Slip's pin). From PR #69's fix rounds 2 and 3 (Slip WP-215), ledger row 41.

## The Slip need

Slip classifies every buffer of a unit as a file it may own, read or rebuild, or as one of Kiln's own buffers, which is no file: the predefines buffer `<built-in>` (with its `<command line>` section), `<stdin>`, the scratch space. It also needs the predefines buffer itself, to read the command line's macros and to order its locations before the main file's.

Today the only public signals are the buffer's name and `SourceManager::is_virtual(file)`. `is_virtual` cannot tell the predefines buffer from `<stdin>`, nor from a module's in-memory copy of a changed file, which Kiln makes as a virtual buffer under the real file's name. So Slip decides by the name, as Kiln does internally: `kiln_source::image_locs::is_predefined(name)` is `name.starts_with('<') && name != "<scratch space>"`, and Kiln's `-E` printer finds the predefines buffer by the name `<built-in>`.

## What is asked

1. `SourceManager::buffer_kind(FileId) -> BufferKind`, set when the buffer is made, with at least `File` (read from disk), `Predefines`, `Stdin`, `Scratch` and `ModuleCopy` (an in-memory copy of a file, under that file's name). Or, as the smallest form, `SourceManager::is_predefined(FileId)` and `SourceManager::predefines() -> Option<FileId>`.
2. **Question:** is a `<command line>` section ever its own buffer, or always a line-marker section of the predefines buffer? Slip's `predefines` assumes the second. Kiln also makes a `<built-in>` buffer for a module's predefines (`kiln_pp/src/modules.rs:1363`, `1406`); Slip's `predefines` takes the first one in `FileId` order, and `root_rank` ranks every one of them as predefines. Which of them is the unit's?

## Reproduction

In any translation unit, the predefines buffer's `file_name` is `<built-in>`, and nothing public but that name says it is not a file. With `-` as the input, the main file is a virtual buffer named `<stdin>`, which `is_virtual` cannot tell from `<built-in>`. A file on disk named `<x>.h` (legal on POSIX) is classified as a Kiln buffer by every name test. No misclassification is known in Slip's use, because every file Slip opens has an absolute name starting with `/`.

## Slip code it deletes

Ledger row 41 lists them with lines:
- `slip_digest/src/owned.rs` `buffer_of` and the two test closures (they call `is_predefined` since fix round 3);
- `slip_digest/src/map.rs` `subject_path` (`starts_with('<')`);
- `slip_kiln/src/session.rs` `predefines` and `slip_kiln/src/ranges.rs` `root_rank` (virtual and named `<built-in>`).

## Size and the migration

**S**: one field per buffer, set where Kiln already makes each kind. It does not block the namespace move on LLVM or on the operator's code.

## Design or implementation

| Part | Kind |
|---|---|
| 1 The buffer kind | **Implementation**, plus a **design question**: which kinds Kiln wants to name, and whether a precompiled header's or module's copy of a buffer keeps its kind. |
| 2 `<command line>` | **Question.** |

## What Slip does until then

The name tests of ledger row 41. Where a test is the same decision as Kiln's `is_predefined`, Slip calls that function, so the decision stays in Kiln; the other instances keep their own test, for the reasons the row gives.
