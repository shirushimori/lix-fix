#!/usr/bin/env bash
#
# The block right after the shebang is the script's "catalog card".
# LixVix parses these #-prefixed lines and shows them in the AutoScripts tab.
#
# Name: My First Auto Script
# Version: 1.0.0
# Author: Your Name Here
# Tags: system, cleanup, demo
# Description: One-line summary of what the script does.
# Extra description lines can follow, still prefixed with '# ', and they
# are appended under the Description. Lists also work:
#   - Requires: curl
#   - Safe to run repeatedly (idempotent)
#
# Usage: ./my-first-auto-script.sh [options]
#   -h, --help      Show this help and exit.
#   -v, --version   Print the version and exit.
#
# Anything after the Usage section is not part of the header.

set -e

NAME="My First Auto Script"
VERSION="1.0.0"

usage() {
    echo "Usage: $0 [options]"
    echo "  -h, --help      Show this help and exit."
    echo "  -v, --version   Print the version and exit."
}

main() {
    case "${1:-}" in
        -h | --help)
            usage
            ;;
        -v | --version)
            echo "$NAME $VERSION"
            ;;
        *)
            echo "Hello from $NAME!"
            ;;
    esac
}

main "$@"