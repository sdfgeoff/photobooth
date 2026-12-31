#!/usr/bin/env bash
# Keep the prebuilt x86-64 binary compatible with older libm releases.
set -eu
mkdir -p target
args=()
for symbol in cosh sinh acosf asinf coshf sinhf atan2f; do
  printf '.symver old_%s,%s@GLIBC_2.2.5\n.globl __wrap_%s\n__wrap_%s: jmp old_%s@PLT\n' "$symbol" "$symbol" "$symbol" "$symbol" "$symbol"
  args+=(-C "link-arg=-Wl,--wrap=$symbol")
done > target/compat.s
as --noexecstack target/compat.s -o target/compat.o
cargo rustc --release --locked --offline -- -C link-arg=target/compat.o "${args[@]}"
strip -o snapbooth target/release/snapbooth
chmod 755 snapbooth
tar -czf snapbooth-linux.tar.gz snapbooth
