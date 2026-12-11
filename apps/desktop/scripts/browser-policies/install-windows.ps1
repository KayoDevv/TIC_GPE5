# Configures Chrome and Edge policies on Windows to download PDFs instead of opening them inline.
$ErrorActionPreference = "Stop"

$policyPaths = @(
  "HKCU:\Software\Policies\Google\Chrome",
  "HKCU:\Software\Policies\Microsoft\Edge"
)

foreach ($path in $policyPaths) {
  New-Item -Path $path -Force | Out-Null
  Set-ItemProperty -Path $path -Name "AlwaysOpenPdfExternally" -Type DWord -Value 1
}

Write-Host "Enabled AlwaysOpenPdfExternally for Google Chrome and Microsoft Edge."
Write-Host "Restart Chrome/Edge for the policy to take effect."
