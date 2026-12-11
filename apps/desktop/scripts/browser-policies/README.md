# Browser Inline-PDF Policy Installers

By default, Google Chrome and Microsoft Edge open `Content-Type: application/pdf` links directly inside the built-in PDFium viewer without saving the file to disk.

Running the OS script below enables the official `AlwaysOpenPdfExternally` browser policy so PDF links are downloaded to disk and immediately quarantined and scanned by Charon Desktop:

- **macOS:** `bash apps/desktop/scripts/browser-policies/install-macos.sh`
- **Linux:** `bash apps/desktop/scripts/browser-policies/install-linux.sh`
- **Windows:** `powershell -ExecutionPolicy Bypass -File apps/desktop/scripts/browser-policies/install-windows.ps1`

Restart Chrome or Edge after running the script.
