# One-command user install for Windows (PowerShell): builds gphotos with
# cargo and installs it under %LOCALAPPDATA%\gphotos-app.
$ErrorActionPreference = "Stop"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo not found — install Rust from https://rustup.rs first"
}
foreach ($tool in "curl.exe", "ffmpeg.exe", "python.exe") {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        Write-Warning "$tool not found — gphotos needs it at runtime (video: ffmpeg; sign-in helpers: python3 + curl)"
    }
}

Push-Location $PSScriptRoot
try {
    Write-Host "building gphotos..."
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    $data = Join-Path $env:LOCALAPPDATA "gphotos-app"
    New-Item -ItemType Directory -Force -Path $data | Out-Null
    Copy-Item "target\release\gphotos.exe" (Join-Path $data "gphotos.exe") -Force
    Copy-Item "companion\gcookies.py" (Join-Path $data "gcookies.py") -Force
    Copy-Item "companion\fifecookies.py" (Join-Path $data "fifecookies.py") -Force
    Write-Host "installed to $data\gphotos.exe"
    Write-Host "run: & `"$data\gphotos.exe`""
    Write-Host "note: add $data to your PATH if 'gphotos' is not recognized"
    Write-Host "Windows note: Chrome/Edge/Brave 127+ cookie decryption is blocked by ABE — see docs\WINDOWS-SIGNIN.md"
} finally {
    Pop-Location
}
