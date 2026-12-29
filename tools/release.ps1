# Builds what gets installed, without the folders of whoever builds it: the compiler writes the path
# of every source file into the program, for its messages when something goes wrong.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$env:USERPROFILE\.rustup" }
# These replace the flags in .cargo/config.toml, so the first one is repeated here.
# Separated by a character that no path has, because paths have spaces.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$env:USERPROFILE=~"
    "--remap-path-prefix=$rustup=rustup"
    "--remap-path-prefix=$cargo=cargo"
    "--remap-path-prefix=$root=smoothly"
) -join [char]0x1f
Push-Location $root
try {
    cargo build --release --target-dir target\dist
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} finally {
    Pop-Location
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
}
$exe = "$root\target\dist\release\smoothly.exe"
$bytes = [IO.File]::ReadAllBytes($exe)
foreach ($e in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
    if ($e.GetString($bytes).IndexOf($env:USERNAME, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "$exe still names $env:USERNAME"
    }
}
"$exe  $([math]::Round($bytes.Length / 1MB, 1)) MB"
