param([string]$Toolchain = "", [switch]$Test)
$ErrorActionPreference = "Stop"
Push-Location "$PSScriptRoot/.."
$previous = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $flags = @()
    if ($previous) { $flags += $previous }
    elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS -split '\s+' }
    foreach ($root in @($PWD.Path, $env:CARGO_HOME, $env:RUSTUP_HOME, $env:USERPROFILE) | Where-Object { $_ }) {
        $flags += "--remap-path-prefix=$root=/build"
        $flags += "--remap-path-prefix=$($root.Replace('\','/'))=/build"
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $arguments = @()
    if ($Toolchain) { $arguments += "+$Toolchain" }
    cargo @arguments build --release --locked
    if ($LASTEXITCODE) { throw 'Release build failed' }
    if ($Test) {
        cargo @arguments test --locked --release -- --include-ignored
        if ($LASTEXITCODE) { throw 'Release tests failed' }
    }
    & "$PSScriptRoot/Verify-Release.ps1"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
    Pop-Location
}
