#!/usr/bin/env bash
# macOS code signing script — reads sign command from carbon.toml and executes it
# Usage: ./sign-macos.sh <file>

set -e

if [ -z "$1" ]; then
  echo "Usage: $0 <file>"
  exit 1
fi

FILE="$1"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
CARBON_TOML="$PROJECT_DIR/carbon.toml"

if [ ! -f "$FILE" ]; then
  echo "Error: File not found: $FILE"
  exit 1
fi

if [ ! -f "$CARBON_TOML" ]; then
  echo "Error: carbon.toml not found at $CARBON_TOML"
  exit 1
fi

# Parse carbon.toml for [signer.macos] section
SIGN_COMMAND=$(sed -n '/\[signer\.macos\]/,/\[/p' "$CARBON_TOML" | grep 'sign_command' | sed 's/.*sign_command[[:space:]]*=[[:space:]]*"\(.*\)".*/\1/')

if [ -z "$SIGN_COMMAND" ]; then
  echo "Error: No [signer.macos] sign_command found in carbon.toml"
  exit 1
fi

# Substitute $FILE with the actual file path
SIGN_COMMAND="${SIGN_COMMAND//\$FILE/$FILE}"

echo "[sign-macos] Signing: $FILE"
echo "[sign-macos] Command: $SIGN_COMMAND"

# Execute the sign command
eval "$SIGN_COMMAND"

echo "[sign-macos] Signed successfully"
