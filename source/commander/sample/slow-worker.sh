#!/bin/sh
# A stand-in for `commander worker` that makes one directory hang, to see what
# the page does while a disk does not answer. The server starts it for every
# operation when COMMANDER_WORKER names this file (see README.md here).
#
# An operation on sample/hangs sleeps for ten minutes without a word. Every
# other operation is handed, unchanged, to the real worker.

here=$(cd "$(dirname "$0")" && pwd)

# The real program: the release build when there is one, else the debug build.
program="$here/../target/release/commander"
if [ ! -x "$program" ]; then
  program="$here/../target/debug/commander"
fi

# The server writes the operation as one line of JSON.
IFS= read -r operation

case "$operation" in
  */sample/hangs*)
    exec sleep 600
    ;;
  *)
    # `exec` makes the real worker this process, so the server's kill reaches it.
    exec "$program" worker <<OPERATION
$operation
OPERATION
    ;;
esac
