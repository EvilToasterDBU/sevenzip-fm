#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cmake -S . -B ../target/kde -DCMAKE_BUILD_TYPE=Release
cmake --build ../target/kde
