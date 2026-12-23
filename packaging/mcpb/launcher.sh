# The bundle's launcher, run by the MCP client as
#   /bin/sh <bundle>/server/launcher.sh <bundle>/server/agent-signer mcp <its arguments>...
# Claude Desktop has been seen to extract a bundle's files at mode 0600 (mcpb issue #294), which
# leaves the binary without its execute bit. This sets the bit and runs the binary in this
# process's place. Run by /bin/sh, the script itself needs no execute bit. Every path is a
# positional parameter and never part of this text, so a path cannot become a command.
set -eu
# the binary inside is for Apple silicon; say so on another Mac rather than "Bad CPU type"
if [ "$(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null)" != 1 ]; then
  echo "agent-keys: this bundle's server is built for Macs with Apple silicon (arm64)" >&2
  exit 1
fi
server=$1
shift
chmod u+x "$server"
exec "$server" "$@"
