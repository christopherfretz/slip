#!/bin/bash
# mkfx.sh: creates the zz fixtures from stdin "@@ fx/path" sections
cur=""
while IFS= read -r line; do
  if [[ "$line" == "@@ "* ]]; then cur="${line#@@ }"; mkdir -p "$(dirname "$cur")"; : > "$cur"; else printf '%s\n' "$line" >> "$cur"; fi
done
