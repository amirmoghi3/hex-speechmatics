param(
    [Parameter(Mandatory)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$iscc = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is required.' }

Push-Location $repo
try {
    Remove-Item Env:HEX_TEST_BUILD -ErrorAction SilentlyContinue
    $env:HEX_VERSION = $Version
    $env:HEX_BUILD_CHANNEL = 'sphex'
    $env:HEX_LOCAL_BUILD = '1'
    $env:TRANSCRIBE_CMAKE_ARGS = '-DGGML_NATIVE=OFF -DTRANSCRIBE_VULKAN=OFF'
    $target = 'x86_64-pc-windows-msvc'
    cargo build --locked --release --target $target --bin hex
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed ($LASTEXITCODE)." }

    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $app = (Resolve-Path (Join-Path $targetDir "$target\release\hex.exe")).Path
    $out = (New-Item -ItemType Directory -Force 'dist').FullName
    & $iscc /Qp "/DExecutable=$app" "/DAppVersion=$Version" "/DOutputDir=$out" (Join-Path $PSScriptRoot 'sphex.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)." }
    Get-Item (Join-Path $out 'sphex.exe')
} finally {
    Pop-Location
}
