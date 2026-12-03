#!/usr/bin/env bash
# Configures Chrome and Edge on macOS to download PDFs instead of opening them inline in PDFium.
set -euo pipefail

defaults write com.google.Chrome AlwaysOpenPdfExternally -bool true
defaults write com.microsoft.Edge AlwaysOpenPdfExternally -bool true

echo "Enabled AlwaysOpenPdfExternally for Google Chrome and Microsoft Edge."
echo "Restart Chrome/Edge for the policy to take effect."
