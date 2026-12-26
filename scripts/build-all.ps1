# Tarkiz build-all — web + Windows desktop + Android APK in one go.
# Usage:
#   ./scripts/build-all.ps1                 # build everything to dist-artifacts/
#   ./scripts/build-all.ps1 -Android        # only the APK
#   ./scripts/build-all.ps1 -Desktop        # only the Windows exe
#   ./scripts/build-all.ps1 -Install        # also `adb install` the APK (needs "Install via USB" on Xiaomi)
[CmdletBinding()]
param(
    [switch]$Android,
    [switch]$Desktop,
    [switch]$Install
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/..").Path
$artifacts = Join-Path $root 'dist-artifacts'
New-Item -ItemType Directory -Force -Path $artifacts | Out-Null

function Find-JavaHome {
    $candidates = @(
        (Join-Path $root '.tools\jdk21-extract\jdk-21.0.13.1+2'),
        $env:JAVA_HOME,
        'C:\Program Files\Android\Android Studio\jbr',
        'C:\Program Files\Java\jdk-21',
        'C:\Program Files\Eclipse Adoptium\jdk-21'
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path (Join-Path $c 'bin\java.exe'))) { return $c }
    }
    return $null
}

Write-Host '== Web UI =='
npm run web:build --prefix $root
if ($LASTEXITCODE -ne 0) { throw 'web build failed' }

if (-not $Android -and -not $Desktop) { $Android = $true; $Desktop = $true }

if ($Desktop) {
    Write-Host '== Desktop (Tauri/Rust release) =='
    cargo build --release --manifest-path "$root/apps/desktop/src-tauri/Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw 'desktop build failed' }
    Copy-Item "$root/apps/desktop/src-tauri/target/release/tarkiz.exe" "$artifacts/Tarkiz-windows-x64.exe" -Force
    Write-Host "Desktop -> $artifacts/Tarkiz-windows-x64.exe"
}

if ($Android) {
    Write-Host '== Android APK =='
    $javaHome = Find-JavaHome
    if (-not $javaHome) { throw 'No JDK 17+ found. Install JDK 21 or place it under .tools\jdk21-extract\' }
    $env:JAVA_HOME = $javaHome
    if (-not $env:ANDROID_HOME -and (Test-Path "$env:LOCALAPPDATA\Android\Sdk")) {
        $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
    }
    Push-Location "$root/apps/android"
    try {
        & .\gradlew.bat assembleDebug --no-daemon
        if ($LASTEXITCODE -ne 0) { throw 'android build failed' }
    } finally { Pop-Location }
    Copy-Item "$root/apps/android/app/build/outputs/apk/debug/app-debug.apk" "$artifacts/tarkiz-android.apk" -Force
    Write-Host "Android -> $artifacts/tarkiz-android.apk"
    if ($Install) {
        $adb = Join-Path $env:ANDROID_HOME 'platform-tools\adb.exe'
        & $adb install -r "$artifacts/tarkiz-android.apk"
    }
}

Write-Host 'Done. Artifacts:'; Get-ChildItem $artifacts | Select-Object Name, Length
