#!/usr/bin/env bash
# Configures Chrome and Edge managed policies on Linux to download PDFs instead of opening inline.
set -euo pipefail

POLICY_JSON='{"AlwaysOpenPdfExternally": true}'

for dir in /etc/opt/chrome/policies/managed /etc/opt/edge/policies/managed; do
  sudo mkdir -p "$dir"
  printf '%s\n' "$POLICY_JSON" | sudo tee "$dir/charon-pdf.json" >/dev/null
done

echo "Installed AlwaysOpenPdfExternally policy for Chrome and Edge."
echo "Restart Chrome/Edge for the policy to take effect."
