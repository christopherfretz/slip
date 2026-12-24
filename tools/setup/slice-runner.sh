#!/bin/bash
# slice-runner.sh: works off $SLIP_WORK/results/order.txt from the top, one line at a time: <label>|<commit>|<modes, by spaces>
# Lines may be added, taken out or put in another order at any time. Ends when $SLIP_WORK/results/runner.stop exists and the list is empty.
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"; R=$SLIP_WORK/results; O=$R/order.txt; touch "$O"
while :; do
  L=$(head -n 1 "$O"); [ -z "$L" ] && { [ -e "$R/runner.stop" ] && exit 0; sleep 20; continue; }
  sed -i 1d "$O"; IFS='|' read -r l h m <<< "$L"
  echo "$(date +%T) start $l" >> "$R/runner.log"; bash "$SLIP_TOOLS/setup/slice.sh" "$l" "$h" $m > "$R/$l-queue.out" 2>&1
  echo "$(date +%T) end $l rc $?" >> "$R/runner.log"
done
