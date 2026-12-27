#!/bin/sh
# An anvil whose port another listener takes after the harness has looked at
# it and before anvil binds it (#685). Until the test holds a port, this names
# its own in a file and waits for the test, which reads the file, to take it:
# the anvil on PATH then finds the address in use and ends. Run again on that
# port it ends the same way; on another port it is an anvil.
dir="${TMPDIR:-/tmp}/agent-signer-it-port-taken-$PPID"
# a line of its own before anvil's: output alone is not anvil's word that it listens
echo "anvil-port-taken: started with $*"
if [ ! -e "$dir/taken" ]; then
  port=
  next=
  for a in "$@"; do
    if [ -n "$next" ]; then port="$a"; fi
    next=
    if [ "$a" = --port ]; then next=1; fi
  done
  echo "$port" > "$dir/port.new" && mv "$dir/port.new" "$dir/port"
  while [ ! -e "$dir/taken" ]; do sleep 0.05; done
fi
exec anvil "$@"
