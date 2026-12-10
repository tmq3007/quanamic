<#
.SYNOPSIS
  Builds a Microsoft Store-ready MSIX package for Quanamic (Dynamic Rust).

.EXAMPLE
  .\packaging\build-msix.ps1                    # Store upload package (unsigned; Store re-signs it)
  .\packaging\build-msix.ps1 -Version 1.0.1.0   # bump version (last number MUST stay 0 for Store)
  .\packaging\build-msix.ps1 -SignTest          # also self-sign a copy for local sideload testing
#>
param(
    [string]$Version = "1.2.0.0",
    [switch]$SignTest,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root    = Split-Path -Parent $PSScriptRoot
$crate   = Join-Path $root "src-tauri"
$dist    = Join-Path $root "dist"
$stage   = Join-Path $dist "msix-stage"
$assets  = Join-Path $stage "Assets"
$iconSrc = Join-Path $crate "icons\icon.png"
$publisher = "CN=5FB25B65-4CCD-40F0-B037-DD1069AA0F94"

if ($Version -notmatch '^\d+\.\d+\.\d+\.0$') {
    throw "Version must look like X.Y.Z.0 (Microsoft Store reserves the last number)."
}

# ---------- Locate Windows SDK tools ----------
$sdkBin = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName "x64\makeappx.exe") } |
    Sort-Object Name -Descending | Select-Object -First 1
if (-not $sdkBin) { throw "Windows 10/11 SDK not found (need makeappx.exe / makepri.exe)." }
$tools    = Join-Path $sdkBin.FullName "x64"
$makeappx = Join-Path $tools "makeappx.exe"
$makepri  = Join-Path $tools "makepri.exe"
$signtool = Join-Path $tools "signtool.exe"

# ---------- 1. Build release exe with local paths scrubbed ----------
if (-not $SkipBuild) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
    $flags = @(
        "--remap-path-prefix=$cargoHome=/cargo",
        "--remap-path-prefix=$($env:USERPROFILE)=/user",
        "--remap-path-prefix=$root=/src",
        "-C", "link-arg=/PDBALTPATH:quanamic.pdb"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = ($flags -join [char]0x1f)
    cargo build --release --manifest-path (Join-Path $crate "Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}
$exe = Join-Path $crate "target\release\quanamic.exe"
if (-not (Test-Path $exe)) { throw "Missing $exe" }

# ---------- 2. Stage package layout ----------
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $assets | Out-Null
Copy-Item $exe (Join-Path $stage "Quanamic.exe")
$soundsDir = Join-Path $root "sounds"
if (Test-Path $soundsDir) {
    Copy-Item $soundsDir (Join-Path $stage "sounds") -Recurse -Force
}
(Get-Content (Join-Path $PSScriptRoot "msix\AppxManifest.xml") -Raw).Replace("__VERSION__", $Version) |
    Set-Content -Path (Join-Path $stage "AppxManifest.xml") -Encoding UTF8

# ---------- 3. Generate Store visual assets from icon.png ----------
Add-Type -AssemblyName System.Drawing
$src = [System.Drawing.Image]::FromFile($iconSrc)

function New-Asset([string]$name, [int]$w, [int]$h, [double]$fill) {
    $bmp = New-Object System.Drawing.Bitmap($w, $h, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.SmoothingMode     = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.PixelOffsetMode   = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $side = [Math]::Round([Math]::Min($w, $h) * $fill)
    $x = [Math]::Round(($w - $side) / 2)
    $y = [Math]::Round(($h - $side) / 2)
    $g.DrawImage($script:src, [System.Drawing.Rectangle]::new($x, $y, $side, $side))
    $g.Dispose()
    $bmp.Save((Join-Path $script:assets $name), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

foreach ($s in @(@{q="scale-100";k=1}, @{q="scale-200";k=2}, @{q="scale-400";k=4})) {
    New-Asset "Square44x44Logo.$($s.q).png"   (44*$s.k)  (44*$s.k)  1.0
    New-Asset "Square150x150Logo.$($s.q).png" (150*$s.k) (150*$s.k) 0.78
    New-Asset "Wide310x150Logo.$($s.q).png"   (310*$s.k) (150*$s.k) 0.86
    New-Asset "StoreLogo.$($s.q).png"         (50*$s.k)  (50*$s.k)  1.0
}
foreach ($t in 16, 24, 32, 48, 256) {
    New-Asset "Square44x44Logo.targetsize-$t.png" $t $t 1.0
    New-Asset "Square44x44Logo.targetsize-$($t)_altform-unplated.png" $t $t 1.0
    New-Asset "Square44x44Logo.targetsize-$($t)_altform-lightunplated.png" $t $t 1.0
}
$src.Dispose()

# ---------- 4. Build resources.pri (maps scale/targetsize variants) ----------
$priConfig = Join-Path $dist "priconfig.xml"
& $makepri createconfig /cf $priConfig /dq en-US /pv 10.0.0 /o | Out-Null
& $makepri new /pr $stage /cf $priConfig /mn (Join-Path $stage "AppxManifest.xml") /of (Join-Path $stage "resources.pri") /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri failed" }
Remove-Item $priConfig -Force

# ---------- 5. Pack MSIX ----------
$msix = Join-Path $dist "Quanamic_$($Version)_x64.msix"
& $makeappx pack /d $stage /p $msix /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed" }
Write-Host "Store upload package: $msix" -ForegroundColor Green

# ---------- 6. Optional: self-signed copy for local sideload test ----------
if ($SignTest) {
    $pfx = Join-Path $dist "QuanamicTest.pfx"
    $pwd = ConvertTo-SecureString -String "rustamic-test" -Force -AsPlainText
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $publisher -and $_.FriendlyName -eq "Quanamic Test" } | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature `
            -FriendlyName "Quanamic Test" -CertStoreLocation "Cert:\CurrentUser\My" `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    }
    Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $pwd | Out-Null
    Export-Certificate -Cert $cert -FilePath (Join-Path $dist "QuanamicTest.cer") | Out-Null

    $testMsix = Join-Path $dist "Quanamic_$($Version)_x64_TEST.msix"
    Copy-Item $msix $testMsix -Force
    & $signtool sign /fd SHA256 /f $pfx /p "rustamic-test" $testMsix | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "signtool failed" }
    Write-Host "Test package (self-signed): $testMsix" -ForegroundColor Yellow
    Write-Host "Install once as admin:  Import-Certificate -FilePath dist\QuanamicTest.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople" -ForegroundColor Yellow
    Write-Host "Then double-click the _TEST.msix (or Add-AppxPackage)." -ForegroundColor Yellow
}
