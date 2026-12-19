#!/bin/sh
# An anvil as 1.11.0 behaves on a cold start (#525): it rejects --odyssey, and
# says so only after 500 ms. Any other arguments go to the anvil on PATH.
sleep 0.5
for a in "$@"; do
  if [ "$a" = --odyssey ]; then
    echo "error: unexpected argument '--odyssey' found" >&2
    exit 2
  fi
done
exec anvil "$@"
