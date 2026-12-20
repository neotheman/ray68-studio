# Installs RAY68 Studio for the current user and puts a shortcut on the desktop.
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

# 1. Copy the app to a permanent place.
$dest = Join-Path $env:LOCALAPPDATA 'Programs\RAY68 Studio'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
$exe = Join-Path $dest 'RAY68 Studio.exe'
$src = Join-Path $here 'RAY68 Studio.exe'
if (-not (Test-Path $src)) { $src = Join-Path $here 'RAY68-Studio.exe' }
if (-not (Test-Path $src)) { $src = Join-Path $here 'target\release\ray68-studio.exe' }
if (-not (Test-Path $src)) { throw 'Download RAY68 Studio.exe from the Releases page, or run: cargo build --release' }
Copy-Item $src $exe -Force
Copy-Item (Join-Path $here 'README.md') $dest -Force
$ico = Join-Path $dest 'RAY68 Studio.ico'
Copy-Item (Join-Path $here 'RAY68 Studio.ico') $ico -Force
Write-Host "App installed: $exe"

# 2. Make sure the saved layer configs are in the app's library.
$lib = Join-Path $env:APPDATA 'RAY68 Studio\data\configs'
New-Item -ItemType Directory -Force -Path $lib | Out-Null
$added = 0
$backup = Join-Path $here 'library-backup\configs'
$files = if (Test-Path $backup) { Get-ChildItem $backup -Filter *.json } else { @() }
foreach ($f in $files) {
    $target = Join-Path $lib $f.Name
    if (-not (Test-Path -LiteralPath $target)) {
        Copy-Item -LiteralPath $f.FullName -Destination $target
        $added++
    }
}
$names = Join-Path $here 'library-backup\layers.json'
$namesDest = Join-Path (Split-Path $lib) 'layers.json'
if ((Test-Path $names) -and -not (Test-Path $namesDest)) { Copy-Item $names $namesDest }
Write-Host "Library: $lib ($((Get-ChildItem $lib -Filter *.json).Count) configs, $added added)"

# 3. Desktop shortcut.
$desktop = [Environment]::GetFolderPath('Desktop')
$lnk = Join-Path $desktop 'RAY68 Studio.lnk'
$shell = New-Object -ComObject WScript.Shell
$s = $shell.CreateShortcut($lnk)
$s.TargetPath = $exe
$s.WorkingDirectory = $dest
$s.IconLocation = "$ico,0"
$s.Description = 'RAY68 Studio - settings for the Akko RAY68'
$s.Save()
Write-Host "Shortcut: $lnk"
Write-Host 'Done.'
