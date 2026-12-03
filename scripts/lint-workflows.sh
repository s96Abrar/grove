#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
OS=darwin
if [ "$(uname -s)" = Linux ]; then
  # Linux preview development (docs/LINUX.md). The macOS branch below is unchanged.
  OS=linux
  case "$(uname -m)" in
    x86_64) ARCH=amd64; SHA=8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8 ;;
    aarch64) ARCH=arm64; SHA=325e971b6ba9bfa504672e29be93c24981eeb1c07576d730e9f7c8805afff0c6 ;;
    *) echo "Workflow linting supports Linux x86_64/aarch64" >&2; exit 1 ;;
  esac
  TOOLS="$PWD/build/tools/actionlint-1.7.12-linux-$ARCH"
else
case "$(uname -m)" in
  arm64) ARCH=arm64; SHA=aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f ;;
  x86_64) ARCH=amd64; SHA=5b44c3bc2255115c9b69e30efc0fecdf498fdb63c5d58e17084fd5f16324c644 ;;
  *) echo "Workflow linting supports macOS arm64/x86_64" >&2; exit 1 ;;
esac
TOOLS="$PWD/build/tools/actionlint-1.7.12-$ARCH"
fi
mkdir -p "$TOOLS"
if [ ! -x "$TOOLS/actionlint" ]; then
  ARCHIVE="$TOOLS/actionlint.tar.gz"
  curl --fail --location --silent --show-error "https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_${OS}_${ARCH}.tar.gz" -o "$ARCHIVE"
  printf '%s  %s\n' "$SHA" "$ARCHIVE" | shasum -a 256 -c -
  tar -xzf "$ARCHIVE" -C "$TOOLS" actionlint
fi
"$TOOLS/actionlint" -shellcheck= -pyflakes= .github/workflows/*.yml
