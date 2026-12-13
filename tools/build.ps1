# Builds dist\Shimatsu-Setup-<version>.exe and dist\Shimatsu-Portable-<version>.exe. Both are the same program: its name says what it does.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location "$root\app"
try {
    # Keeps the name of whoever built it out of the exe, and builds in the C runtime a fresh Windows doesn't have.
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$root=.", '-Ctarget-feature=+crt-static' -join [char]0x1f
    cargo build --release --locked --offline --target-dir target-release
    if ($LASTEXITCODE) { throw 'Shimatsu did not build.' }
    $exe = "$root\app\target-release\release\shimatsu.exe"
    $bytes = [IO.File]::ReadAllBytes($exe)
    foreach ($text in [Text.Encoding]::Latin1.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)) {
        if ($text -match '(?i)vcruntime140|api-ms-win-crt') { throw 'shimatsu.exe needs the Visual C++ runtime.' }
        if ($text -match '(?i)users[\\/]+' + [regex]::Escape($env:USERNAME)) { throw 'shimatsu.exe contains the name of whoever built it.' }
        if ($text -match 'SHIMATSU_TRY') { throw 'shimatsu.exe was built with the switches for tests.' }
    }
    $version = (Select-String Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    New-Item -ItemType Directory -Force "$root\dist" | Out-Null
    foreach ($kind in 'Setup', 'Portable') { Copy-Item $exe "$root\dist\Shimatsu-$kind-$version.exe" }
    "Now sign dist\Shimatsu-Setup-$version.exe with the suite's key. Without that, Seikatsu refuses it."
    Get-FileHash "$root\dist\Shimatsu-*-$version.exe" | Format-List Path, Hash
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    Pop-Location
}
