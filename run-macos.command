#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ ! -x target/QuickShot.app/Contents/MacOS/QuickShot ]]; then
    bash packaging/macos/build.sh
fi
open target/QuickShot.app
