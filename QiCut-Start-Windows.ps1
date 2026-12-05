# QiCut launcher that prefers the optional, license-documented portable FFmpeg tools.
[CmdletBinding()]
param([Parameter(ValueFromRemainingArguments = $true)][string[]] $QiCutArguments)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$qiCutRoot = [IO.Path]::GetFullPath($PSScriptRoot)
$desktopPath = Join-Path $qiCutRoot 'qicut-desktop.exe'
if (!(Test-Path -LiteralPath $desktopPath -PathType Leaf)) { throw "QiCut desktop executable is missing: $desktopPath" }
$ffmpegPath = Join-Path $qiCutRoot 'media-tools\ffmpeg.exe'
$ffprobePath = Join-Path $qiCutRoot 'media-tools\ffprobe.exe'
if ((Test-Path -LiteralPath $ffmpegPath -PathType Leaf) -and (Test-Path -LiteralPath $ffprobePath -PathType Leaf)) {
    $env:QICUT_FFMPEG = $ffmpegPath
    $env:QICUT_FFPROBE = $ffprobePath
}
Push-Location $qiCutRoot
try {
    & $desktopPath @QiCutArguments
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
