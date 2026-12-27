#!/bin/bash
# w.sh <file>: wait up to 170 s for an exit line
for i in $(seq 1 17); do grep -q ^exit $1 2>/dev/null && break; sleep 10; done; tail -${2:-3} $1 2>/dev/null | cut -c1-300
