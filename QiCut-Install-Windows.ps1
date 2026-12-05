# QiCut per-user installer for a verified QiCut portable package.
[CmdletBinding()]
param([string] $PackageDirectory = $PSScriptRoot)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-QiCutSha256([string] $Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-QiCutSafeRelativePath([string] $RelativePath) {
    if ([string]::IsNullOrWhiteSpace($RelativePath) -or $RelativePath.Contains(':') -or [IO.Path]::IsPathRooted($RelativePath)) {
        throw "QiCut package contains an invalid path: $RelativePath"
    }
    $parts = $RelativePath.Replace('/', '\').Split('\')
    if ($parts | Where-Object { $_ -eq '..' -or $_ -eq '.' -or [string]::IsNullOrWhiteSpace($_) }) {
        throw "QiCut package path escapes its root: $RelativePath"
    }
}

function Assert-QiCutNoReparsePoints([string] $Root, [string] $RelativePath) {
    $current = [IO.Path]::GetFullPath($Root)
    foreach ($part in $RelativePath.Replace('/', '\').Split('\')) {
        $current = Join-Path $current $part
        if (!(Test-Path -LiteralPath $current)) { throw "QiCut package file is missing: $RelativePath" }
        $item = Get-Item -LiteralPath $current -Force
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut package contains a reparse point: $RelativePath" }
    }
}

$packageRoot = [IO.Path]::GetFullPath($PackageDirectory).TrimEnd('\')
$packageRootItem = Get-Item -LiteralPath $packageRoot -Force
if (!$packageRootItem.PSIsContainer -or (($packageRootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)) { throw 'QiCut package root is not a regular directory' }
$manifestPath = Join-Path $packageRoot 'QiCut-PACKAGE.json'
if (!(Test-Path -LiteralPath $manifestPath -PathType Leaf)) { throw 'QiCut package manifest is missing' }
$manifestItem = Get-Item -LiteralPath $manifestPath -Force
if (($manifestItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw 'QiCut package manifest must not be a reparse point' }
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
if ($manifest.product -ne 'QiCut' -or $manifest.schema_version -ne 1 -or !$manifest.files) { throw 'Unsupported QiCut package manifest' }

foreach ($record in $manifest.files) {
    Assert-QiCutSafeRelativePath $record.path
    Assert-QiCutNoReparsePoints $packageRoot $record.path
    $sourcePath = Join-Path $packageRoot ($record.path.Replace('/', '\'))
    $sourceItem = Get-Item -LiteralPath $sourcePath -Force
    if ($sourceItem.PSIsContainer -or $sourceItem.Length -ne [long]$record.bytes -or (Get-QiCutSha256 $sourcePath) -ne $record.sha256) {
        throw "QiCut package integrity check failed: $($record.path)"
    }
}

$programsRoot = Join-Path $env:LOCALAPPDATA 'Programs'
$installRoot = Join-Path $programsRoot 'QiCut'
if (Test-Path -LiteralPath $installRoot) { throw "QiCut is already installed at $installRoot. Use QiCut-Uninstall-Windows.ps1 before replacing this package." }
[IO.Directory]::CreateDirectory($programsRoot) | Out-Null
$programsItem = Get-Item -LiteralPath $programsRoot -Force
if (($programsItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw 'QiCut Programs directory is a reparse point' }
$stagingRoot = Join-Path $programsRoot ('.QiCut-install-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($stagingRoot) | Out-Null
$stageInstalled = $false
try {
    foreach ($record in $manifest.files) {
        $relative = $record.path.Replace('/', '\')
        Assert-QiCutSafeRelativePath $relative
        $sourcePath = Join-Path $packageRoot $relative
        $destinationPath = Join-Path $stagingRoot $relative
        [IO.Directory]::CreateDirectory((Split-Path -Parent $destinationPath)) | Out-Null
        [IO.File]::Copy($sourcePath, $destinationPath, $false)
        if ((Get-QiCutSha256 $destinationPath) -ne $record.sha256) { throw "QiCut install copy hash mismatch: $relative" }
    }
    [IO.File]::Copy($manifestPath, (Join-Path $stagingRoot 'QiCut-PACKAGE.json'), $false)
    $installMetadata = [ordered]@{ product = 'QiCut'; install_directory = $installRoot; package_sha256 = Get-QiCutSha256 $manifestPath }
    [IO.File]::WriteAllText((Join-Path $stagingRoot 'QiCut-INSTALL.json'), (ConvertTo-Json $installMetadata -Depth 4) + "`n", [Text.UTF8Encoding]::new($false))
    [IO.Directory]::Move($stagingRoot, $installRoot)
    $stageInstalled = $true
} finally {
    if (!$stageInstalled -and (Test-Path -LiteralPath $stagingRoot)) { Remove-Item -LiteralPath $stagingRoot -Recurse -Force }
}

$startMenuRoot = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\QiCut'
[IO.Directory]::CreateDirectory($startMenuRoot) | Out-Null
$startMenuItem = Get-Item -LiteralPath $startMenuRoot -Force
if (($startMenuItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw 'QiCut Start menu folder is a reparse point' }
$shortcutPath = Join-Path $startMenuRoot 'QiCut.lnk'
$launcherPath = Join-Path $installRoot 'QiCut-Start-Windows.ps1'
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($shortcutPath)
$shortcut.TargetPath = Join-Path $PSHOME 'powershell.exe'
$shortcut.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $launcherPath + '"'
$shortcut.WorkingDirectory = $installRoot
$shortcut.Description = 'QiCut native video editor'
$shortcut.Save()
Write-Output "QiCut installed for the current Windows user at $installRoot"
Write-Output 'QiCut projects and user settings are kept outside the install directory.'
