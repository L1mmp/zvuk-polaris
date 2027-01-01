param(
    [ValidateSet('x64','x86')] [string]$Arch = 'x64',
    [string]$Wix = 'wix'
)
$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot\.."
try {
    $target = 'x86_64-pc-windows-msvc'
    $component = '24BE9289-6BC2-43CB-AD53-196D34A1973B'
    if ($Arch -eq 'x86') {
        $target = 'i686-pc-windows-msvc'
        $component = 'CF1CE939-D2D3-4E0C-8BAA-C428D507CEE4'
    }
    if (!$env:CARGO_ENCODED_RUSTFLAGS) {
        $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=/build", '-C', 'target-feature=+crt-static') -join [char]31
    }
    $version = (Select-String '^version = "([^"]+)"' Cargo.toml).Matches[0].Groups[1].Value
    $release = "target\$target\release"
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    cargo build --release --locked --target $target
    if ($LASTEXITCODE) { throw 'Cargo build failed' }
    $icon = Get-ChildItem "$release\build" -Recurse -Filter mobius.ico |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    $notices = "$release\ThirdPartyNotices.txt"
    python packaging\notices.py $target $notices
    if ($LASTEXITCODE) { throw 'Could not collect dependency licenses' }
    & $Wix build packaging\Polaris.wxs -arch $Arch -pdbtype none -d "Version=$version" `
        -d "ComponentGuid=$component" -d "Exe=$release\zvuk-nocturne.exe" -d "Icon=$($icon.FullName)" `
        -d "Notices=$notices" -o "dist\Zvuk-Polaris-$version-$Arch.msi"
    if ($LASTEXITCODE) { throw 'WiX build failed' }
} finally {
    Pop-Location
}
