param([string]$Exe = "target/release/traceview.exe")
$ErrorActionPreference = "Stop"
$file = Get-Item -LiteralPath $Exe
$bytes = [IO.File]::ReadAllBytes($file.FullName)
$ascii = [Text.Encoding]::ASCII.GetString($bytes)
$utf16 = [Text.Encoding]::Unicode.GetString($bytes)
$version = (Select-String -Path "$PSScriptRoot/../Cargo.toml" -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$errors = @()
$profile = ((Get-Content -Raw "$PSScriptRoot/../Cargo.toml") -split '\[profile\.release\]')[-1] -split '(?m)^\[' | Select-Object -First 1
foreach ($option in @('lto\s*=\s*true','codegen-units\s*=\s*1','strip\s*=\s*true')) {
    if ($profile -notmatch "(?m)^$option\s*$") { $errors += "Missing release option $option" }
}
if ($file.VersionInfo.ProductName -ne 'TraceView' -or $file.VersionInfo.ProductVersion -ne $version -or $file.VersionInfo.FileVersion -ne "$version.0") { $errors += 'Missing or incorrect version information' }
if (!$ascii.Contains('asInvoker') -or !$ascii.Contains('PerMonitorV2')) { $errors += 'Missing application manifest' }
if ($ascii -match '(?i)[A-Z]:[\\/]Users[\\/]' -or $utf16 -match '(?i)[A-Z]:[\\/]Users[\\/]') { $errors += 'Embedded Windows user profile path' }
if ($errors.Count) { throw ($errors -join ', ') }
Write-Output "Verified TraceView $version ($($file.Length) bytes)"
