# QiCut per-user uninstaller. Only files listed in the installed package manifest are removed.
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-QiCutSha256([string] $Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-QiCutSafeRelativePath([string] $RelativePath) {
    if ([string]::IsNullOrWhiteSpace($RelativePath) -or $RelativePath.Contains(':') -or [IO.Path]::IsPathRooted($RelativePath)) {
        throw "QiCut install manifest contains an invalid path: $RelativePath"
    }
    $parts = $RelativePath.Replace('/', '\').Split('\')
    if ($parts | Where-Object { $_ -eq '..' -or $_ -eq '.' -or [string]::IsNullOrWhiteSpace($_) }) {
        throw "QiCut install path escapes its root: $RelativePath"
    }
}

$installRoot = [IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\')
$expectedRoot = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Programs\QiCut')).TrimEnd('\')
if (![string]::Equals($installRoot, $expectedRoot, [StringComparison]::OrdinalIgnoreCase)) { throw 'QiCut uninstaller must run from the current-user QiCut install directory' }
$rootItem = Get-Item -LiteralPath $installRoot -Force
if (($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw 'QiCut install root is a reparse point' }
$metadataPath = Join-Path $installRoot 'QiCut-INSTALL.json'
$manifestPath = Join-Path $installRoot 'QiCut-PACKAGE.json'
if (!(Test-Path -LiteralPath $metadataPath -PathType Leaf) -or !(Test-Path -LiteralPath $manifestPath -PathType Leaf)) { throw 'QiCut install metadata is missing; refusing to remove files' }
foreach ($metadataFile in @($metadataPath, $manifestPath)) {
    $metadataItem = Get-Item -LiteralPath $metadataFile -Force
    if (($metadataItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw 'QiCut install metadata must not be a reparse point' }
}
$metadata = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
if ($metadata.product -ne 'QiCut' -or $manifest.product -ne 'QiCut' -or $manifest.schema_version -ne 1) { throw 'QiCut install metadata is invalid' }
if (![string]::Equals([IO.Path]::GetFullPath($metadata.install_directory).TrimEnd('\'), $installRoot, [StringComparison]::OrdinalIgnoreCase)) { throw 'QiCut install path marker does not match the current directory' }
if ((Get-QiCutSha256 $manifestPath) -ne $metadata.package_sha256) { throw 'QiCut package manifest has changed; refusing to uninstall' }
$installedDirectories = @(Get-ChildItem -LiteralPath $installRoot -Directory -Recurse -Force)
foreach ($directory in $installedDirectories) {
    if (($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut install contains a reparse point; refusing to continue: $($directory.FullName)" }
}

$filesToRemove = @()
foreach ($record in $manifest.files) {
    Assert-QiCutSafeRelativePath $record.path
    $relative = $record.path.Replace('/', '\')
    $path = Join-Path $installRoot $relative
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { continue }
    $current = $installRoot
    foreach ($part in $relative.Split('\')) {
        $current = Join-Path $current $part
        $item = Get-Item -LiteralPath $current -Force
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut install contains a reparse point; refusing to continue: $relative" }
    }
    if ((Get-QiCutSha256 $path) -ne $record.sha256) { throw "QiCut file was modified after installation; refusing partial uninstall: $relative" }
    $filesToRemove += $path
}

$shortcutPath = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\QiCut\QiCut.lnk'
if (Test-Path -LiteralPath $shortcutPath -PathType Leaf) {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $expectedLauncher = Join-Path $installRoot 'QiCut-Start-Windows.ps1'
    if ($shortcut.Arguments -like ('*' + $expectedLauncher + '*')) { Remove-Item -LiteralPath $shortcutPath -Force }
}
foreach ($path in $filesToRemove) { Remove-Item -LiteralPath $path -Force }
Remove-Item -LiteralPath $manifestPath -Force
Remove-Item -LiteralPath $metadataPath -Force

$directories = Get-ChildItem -LiteralPath $installRoot -Directory -Recurse -Force | Sort-Object { $_.FullName.Length } -Descending
foreach ($directory in $directories) {
    if (($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut install contains an unexpected directory junction: $($directory.FullName)" }
    if (!(Get-ChildItem -LiteralPath $directory.FullName -Force | Select-Object -First 1)) { [IO.Directory]::Delete($directory.FullName, $false) }
}
if (!(Get-ChildItem -LiteralPath $installRoot -Force | Select-Object -First 1)) { [IO.Directory]::Delete($installRoot, $false) }
Write-Output 'QiCut application files were removed. User settings and projects were preserved.'
