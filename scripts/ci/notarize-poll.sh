#!/usr/bin/env bash
# macOS notarization polling script
# Usage: ./notarize-poll.sh <file> <apple_id> <app_password> <team_id>

set -e

if [ $# -lt 4 ]; then
  echo "Usage: $0 <file> <apple_id> <app_password> <team_id>"
  exit 1
fi

FILE="$1"
APPLE_ID="$2"
APP_PASSWORD="$3"
TEAM_ID="$4"

echo "[notarize-poll] Submitting for notarization: $FILE"

# Submit for notarization
REQUEST_UUID=$(xcrun notarytool submit "$FILE" \
  --apple-id "$APPLE_ID" \
  --password "$APP_PASSWORD" \
  --team-id "$TEAM_ID" \
  --wait \
  --output-format json | jq -r '.id')

if [ -z "$REQUEST_UUID" ]; then
  echo "Error: Failed to submit for notarization"
  exit 1
fi

echo "[notarize-poll] Request ID: $REQUEST_UUID"
echo "[notarize-poll] Waiting for notarization approval..."

# Poll for notarization status
MAX_ATTEMPTS=120
ATTEMPT=0

while [ $ATTEMPT -lt $MAX_ATTEMPTS ]; do
  STATUS=$(xcrun notarytool info "$REQUEST_UUID" \
    --apple-id "$APPLE_ID" \
    --password "$APP_PASSWORD" \
    --team-id "$TEAM_ID" \
    --output-format json | jq -r '.status')

  case "$STATUS" in
    Accepted)
      echo "[notarize-poll] Notarization approved!"
      xcrun stapler staple "$FILE"
      echo "[notarize-poll] Stapler applied successfully"
      exit 0
      ;;
    Rejected)
      echo "Error: Notarization was rejected"
      exit 1
      ;;
    In\ Progress)
      echo "[notarize-poll] Still processing... (attempt $((ATTEMPT + 1))/$MAX_ATTEMPTS)"
      sleep 30
      ;;
    *)
      echo "Unknown status: $STATUS"
      sleep 30
      ;;
  esac

  ATTEMPT=$((ATTEMPT + 1))
done

echo "Error: Notarization timed out after $MAX_ATTEMPTS attempts"
exit 1
