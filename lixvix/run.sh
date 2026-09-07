#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

. "$HOME/.cargo/env"

cargo run