# Verify outcome when a namespace move drops a failed candidate

Complete the failed-attempt proof in WP-345 and WP-391 for namespace
migration. A namespace move can remove a previously considered,
non-selected overload or partial specialization from lookup, including
from a nested substitution. When Kiln records that the missing or
changed attempt was failed or discarded in every image where it
occurs, and proves that each selection it fed has the same outcome
under the migration rules, count the observer as `verified_by_outcome`
if every other finding already qualifies.

Keep the evidence for each changed attempt and report its selection
proof. Follow the recorded selection places and outer-substitution
links. Require the selected operation, its relevant operands and the
consuming specialization or other enclosing result to agree. A
missing record, incomplete place, reader disagreement, changed
selection or changed result keeps the finding. Preserve strict
comparison and existing outcome-tier preconditions. Ask Kiln for a
missing typed place or outcome with a reduced reproducer if the
existing records cannot carry the proof.

Fixtures cover the loss of the non-viable streaming template and its
nested printer match when a `TimeRecord`-like type changes namespaces,
and the loss of a rejected `unique_ptr` overload candidate at
unaffected pointer calls such as those in `VirtualFileSystem.cpp`
and `YAMLTraits.cpp`. The positives preserve the selected operation
and enclosing result. The negatives change the selected overload or
printer specialization, or withhold a required selection witness.

Done when reduced positives qualify by outcome, negatives still
refuse or reject, and the three original SupportTests observers lose
the 2, 3 and 5 unproven-attempt findings on the measured WP-450 image.
Record any independent remaining findings. Keep zero wrong outcomes.
