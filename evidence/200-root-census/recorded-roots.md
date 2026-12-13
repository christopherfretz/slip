# Recorded roots in the WP-5229 slice

`ee2a10248` on Kiln `b2f3c9331` moved 1,344 of 2,837 owned units.
Round five has 1,493 owned stayers and 1,562 total stay rows. The census joins
every one of the 270 adopted pin keys to its first accepted round and typed
EDTS site. Of the final stay rows, 1,553 reach a recorded pin. The other nine
end at two rebuilt-opening records, one declared-only entity, and six unnamed
positional ties. All 1,562 keys match the summary side list.

The two largest recorded roots reach 1,169 distinct stay rows. They overlap on
six recorded paths. All three `endian::read` overloads lead to the `operator~`
pin in this run. In the earlier M-4 run they lead to the `yaml::IO` pin, while
the total movers were effectively unchanged. This shift makes single-root
removal the test for exclusivity.

**Sole** counts stay rows with one recorded terminal. **Shared** counts rows
with multiple recorded terminals, including rules that are independent of
refusal pins. Fifty rows have truncated witnesses. They reach `yaml::IO` and
have an incomplete root set. Counts include the root itself and cover all
final stay rows. The one-pin removal replay will measure owned units that
actually become movers. Any such fold change still requires replanning and
verification before counting it as a migration gain.

The classification identifies the rejecting gate. Member placement, anchor
binding, and image lookup consume Kiln evidence. The refusal class alone
leaves open whether the producer lacks evidence or Slip supplied the wrong
site or projection. Macro-body admission is a Slip rule based on Kiln ranges
and binding records. The BitmaskEnum operator site gave seven keys in one
refusal, so the replay also removes that full site and then both large roots.

| Rank | Root key | Entity | Sole | Shared | Incomplete | Pin site file | Rejecting gate |
| ---: | --- | --- | ---: | ---: | ---: | --- | --- |
| 1 | `add4c9c9391d` | `llvm::yaml::IO` | 626 | 22 | 50 | YAMLTraits.cpp | Kiln declarator placement |
| 2 | `2a0d317f1960` | `llvm::BitmaskEnumDetail::operator~` | 460 | 17 | 0 | BitmaskEnum.h | Slip macro-body rule |
| 3 | `3884af7a24a2` | `llvm::sys::getSwappedBytes` | 15 | 0 | 0 | SwapByteOrder.h | Kiln anchor binding |
| 4 | `37cdf5887813` | `llvm::cl::applicator` | 9 | 0 | 0 | CommandLine.h | Kiln projected image lookup |
| 5 | `c87942dec4b9` | `llvm::BitmaskEnumDetail::any` | 9 | 0 | 0 | BitmaskEnum.h | Slip macro-body rule |
| 6 | `4ccdcc11b6d8` | `llvm::adl_detail::end_impl` | 8 | 0 | 0 | ADL.h | Kiln anchor binding |
| 7 | `732383253043` | `llvm::adl_detail::begin_impl` | 8 | 0 | 0 | ADL.h | Kiln anchor binding |
| 8 | `4d4e8d355d73` | `llvm::detail::unit` | 7 | 0 | 0 | Chrono.h | Kiln projected image lookup |
| 9 | `937fb8e74c22` | `llvm::yaml::MappingTraits` | 7 | 0 | 0 | YAMLTraits.h | Kiln projected image lookup |
| 10 | `ca9342bc6cc4` | `llvm::yaml::ScalarEnumerationTraits` | 6 | 0 | 0 | YAMLTraits.h | Kiln projected image lookup |
| 11 | `e8869f5878b0` | `llvm::adl_detail::rbegin_impl` | 6 | 0 | 0 | ADL.h | Kiln anchor binding |
| 12 | `f098d2e89955` | `llvm::adl_detail::rend_impl` | 6 | 0 | 0 | ADL.h | Kiln anchor binding |
| 13 | `126ede9d72ef` | `llvm::ilist_detail::is_valid_option` | 5 | 0 | 0 | ilist_node_options.h | Kiln projected image lookup |
| 14 | `ba5c6e1b87a0` | `llvm::yaml::SequenceTraits` | 5 | 0 | 0 | YAMLTraits.h | Kiln projected image lookup |
| 15 | `cfd858117f5d` | `llvm::yaml::SequenceElementTraits` | 5 | 0 | 0 | YAMLTraits.h | Slip macro-body rule |
| 16 | `3893252507db` | `llvm::FoldingSetTrait (enum specialization)` | 4 | 0 | 0 | FoldingSet.h | Kiln anchor binding |
| 17 | `4133d661c035` | `llvm::ilist_detail::extract_sentinel_tracking` | 4 | 0 | 0 | ilist_node_options.h | Kiln projected image lookup |
| 18 | `5a6f749d96bf` | `llvm::ilist_detail::extract_iterator_bits` | 4 | 0 | 0 | ilist_node_options.h | Kiln projected image lookup |
| 19 | `85c74119f99d` | `llvm::adl_detail::size_impl` | 4 | 0 | 0 | ADL.h | Kiln anchor binding |
| 20 | `d12b7a5955fe` | `llvm::ilist_detail::extract_tag` | 4 | 0 | 0 | ilist_node_options.h | Kiln projected image lookup |

Four recorded stayers also put `llvm::ilist_detail::extract_parent` in the
cutoff tie. The full TSV includes its key, every joining-round class, and all
site files and byte ranges for every pin.
