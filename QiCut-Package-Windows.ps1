# QiCut Windows x64 portable distribution builder.
[CmdletBinding()]
param(
    [string] $OutputDirectory,
    [string] $FfmpegBinDirectory,
    [string] $FfmpegLicenseFile,
    [switch] $Offline
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-QiCutSha256([string] $Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-QiCutRegularFile([string] $Path, [string] $Label) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "$Label is missing: $Path" }
    $item = Get-Item -LiteralPath $Path -Force
    if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "$Label must not be a reparse point: $Path" }
}

function Copy-QiCutPinnedFile([string] $Source, [string] $Destination, [string] $ExpectedHash) {
    Assert-QiCutRegularFile $Source 'QiCut package input'
    $actual = Get-QiCutSha256 $Source
    if ($actual -ne $ExpectedHash) { throw "QiCut package input failed its SHA-256 pin: $Source" }
    $parent = Split-Path -Parent $Destination
    [IO.Directory]::CreateDirectory($parent) | Out-Null
    [IO.File]::Copy($Source, $Destination, $false)
    if ((Get-QiCutSha256 $Destination) -ne $ExpectedHash) { throw "QiCut package copy hash mismatch: $Destination" }
}

$repoRoot = [IO.Path]::GetFullPath($PSScriptRoot)
$manifestPath = Join-Path $repoRoot 'Cargo.toml'
Assert-QiCutRegularFile $manifestPath 'QiCut workspace manifest'
$workspaceManifest = Get-Content -LiteralPath $manifestPath -Raw
$versionMatch = [regex]::Match($workspaceManifest, '(?ms)^\[workspace\.package\]\s+version\s*=\s*"([^\"]+)"')
if (!$versionMatch.Success) { throw 'QiCut workspace version could not be resolved' }
$version = $versionMatch.Groups[1].Value

$rustHost = (& rustc -vV | Where-Object { $_ -like 'host: *' } | Select-Object -First 1) -replace '^host:\s*', ''
if ($LASTEXITCODE -ne 0 -or $rustHost -notmatch '^x86_64-pc-windows-') {
    throw "QiCut portable packages currently require an x86_64 Windows Rust host; found '$rustHost'"
}

$cargoArgs = @('build', '--workspace', '--release', '--locked')
if ($Offline) { $cargoArgs += '--offline' }
Push-Location $repoRoot
try {
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "QiCut release build failed with exit code $LASTEXITCODE" }
    $metadata = (& cargo metadata --no-deps --format-version 1 | ConvertFrom-Json)
    if ($LASTEXITCODE -ne 0) { throw 'QiCut Cargo metadata lookup failed after the build' }
} finally {
    Pop-Location
}
$targetDirectory = [IO.Path]::GetFullPath($metadata.target_directory)
$releaseDirectory = Join-Path $targetDirectory 'release'

if (!$OutputDirectory) { $OutputDirectory = Join-Path $repoRoot 'QiCut-Distribution-Windows-x64' }
$packageRoot = [IO.Path]::GetFullPath($OutputDirectory)
$repoPrefix = $repoRoot.TrimEnd('\') + '\'
if (!$packageRoot.StartsWith($repoPrefix, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'QiCut package output must be inside the QiCut workspace so the release is easy to review and clean up.'
}
if (Test-Path -LiteralPath $packageRoot) { throw "QiCut package output already exists; choose a fresh folder: $packageRoot" }
[IO.Directory]::CreateDirectory($packageRoot) | Out-Null

$runtimeFiles = @(
    @('QiCut-MODNet.onnx', '25f165da9bfd30830a575f1f0490f1acd995975cb349bc02f3d79332e1fe5cf6'),
    @('QiCut-FaceLandmarker.task', '64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff'),
    @('QiCut-Person-Segmenter.tflite', '490e9ea734313e0de10fa0cd9e3c6133e36ea4db2b7a49bde9ef019f72796b8e'),
    @('onnxruntime.dll', '9a57bad0bf1c141d64f2cf735c7fbf2adac2d0e6567b5d5e3bdd8917e8e720c4'),
    @('onnxruntime_providers_shared.dll', '5839c4718a980f20d44c38df2c3e2338639126613a80190e4ef692a60719addb')
)
$binaryFiles = @('qicut-desktop.exe', 'qicut-mcp.exe', 'qicut.exe', 'qicut-init.exe')
foreach ($binary in $binaryFiles) {
    $source = Join-Path $releaseDirectory $binary
    Assert-QiCutRegularFile $source 'QiCut release binary'
    [IO.File]::Copy($source, (Join-Path $packageRoot $binary), $false)
}
foreach ($runtime in $runtimeFiles) {
    Copy-QiCutPinnedFile (Join-Path $releaseDirectory $runtime[0]) (Join-Path $packageRoot $runtime[0]) $runtime[1]
}

$documentFiles = @(
    'QiCut-README.md',
    'QiCut-MCP-API.md',
    'QiCut-SYSTEM-PROMPT.md',
    'QiCut-THIRD-PARTY-NOTICES.md',
    'QiCut-WINDOWS-DISTRIBUTION.md',
    'crates/qicut-vision/QiCut-BiRefNet-LICENSE.txt',
    'crates/qicut-vision/QiCut-MODNet-LICENSE.txt',
    'crates/qicut-vision/QiCut-MediaPipe-LICENSE.txt',
    'crates/qicut-vision/QiCut-Person-Segmenter-LICENSE.txt',
    'crates/qicut-vision/QiCut-ViTMatte-LICENSE.txt',
    'crates/qicut-vision/QiCut-ViTMatte-MIT-LICENSE.txt',
    'crates/qicut-vision/QiCut-ONNXRUNTIME-LICENSE.txt',
    'crates/qicut-vision/QiCut-ONNXRUNTIME-ThirdPartyNotices.txt',
    'crates/qicut-vision/QiCut-ORT-Runtime.json'
)
foreach ($document in $documentFiles) {
    Assert-QiCutRegularFile (Join-Path $repoRoot $document) 'QiCut distribution document'
    [IO.File]::Copy((Join-Path $repoRoot $document), (Join-Path $packageRoot (Split-Path -Leaf $document)), $false)
}
$skillsSource = Join-Path $repoRoot 'QiCut-Skills'
if (!(Test-Path -LiteralPath $skillsSource -PathType Container)) { throw 'QiCut skills directory is missing' }
$skillItems = @((Get-Item -LiteralPath $skillsSource -Force)) + @(Get-ChildItem -LiteralPath $skillsSource -Force -Recurse)
foreach ($skillItem in $skillItems) {
    if (($skillItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut skills package contains a reparse point: $($skillItem.FullName)" }
}
Copy-Item -LiteralPath $skillsSource -Destination (Join-Path $packageRoot 'QiCut-Skills') -Recurse
foreach ($scriptName in @('QiCut-Start-Windows.ps1', 'QiCut-Install-Windows.ps1', 'QiCut-Uninstall-Windows.ps1')) {
    Assert-QiCutRegularFile (Join-Path $repoRoot $scriptName) 'QiCut distribution script'
    [IO.File]::Copy((Join-Path $repoRoot $scriptName), (Join-Path $packageRoot $scriptName), $false)
}

if ([string]::IsNullOrWhiteSpace($FfmpegBinDirectory) -xor [string]::IsNullOrWhiteSpace($FfmpegLicenseFile)) {
    throw 'Supply both FfmpegBinDirectory and FfmpegLicenseFile, or neither.'
}
if ($FfmpegBinDirectory) {
    $ffmpegRoot = [IO.Path]::GetFullPath($FfmpegBinDirectory)
    $ffmpegRootItem = Get-Item -LiteralPath $ffmpegRoot -Force
    if (!$ffmpegRootItem.PSIsContainer -or (($ffmpegRootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)) { throw 'QiCut FFmpeg bin directory must be a regular directory' }
    $ffmpegDestination = Join-Path $packageRoot 'media-tools'
    [IO.Directory]::CreateDirectory($ffmpegDestination) | Out-Null
    foreach ($toolName in @('ffmpeg.exe', 'ffprobe.exe')) {
        $toolSource = Join-Path $ffmpegRoot $toolName
        Assert-QiCutRegularFile $toolSource 'QiCut optional FFmpeg executable'
        [IO.File]::Copy($toolSource, (Join-Path $ffmpegDestination $toolName), $false)
    }
    foreach ($dependency in (Get-ChildItem -LiteralPath $ffmpegRoot -Filter '*.dll' -File -Force)) {
        if (($dependency.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut FFmpeg dependency must not be a reparse point: $($dependency.FullName)" }
        [IO.File]::Copy($dependency.FullName, (Join-Path $ffmpegDestination $dependency.Name), $false)
    }
    Assert-QiCutRegularFile $FfmpegLicenseFile 'QiCut FFmpeg license notice'
    [IO.File]::Copy([IO.Path]::GetFullPath($FfmpegLicenseFile), (Join-Path $packageRoot 'QiCut-FFmpeg-LICENSE.txt'), $false)
}

$packageFiles = Get-ChildItem -LiteralPath $packageRoot -File -Recurse -Force | Sort-Object FullName
$fileRecords = foreach ($file in $packageFiles) {
    if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "QiCut package unexpectedly contains a reparse point: $($file.FullName)" }
    $relativePath = $file.FullName.Substring($packageRoot.Length + 1).Replace('\', '/')
    [ordered]@{ path = $relativePath; bytes = $file.Length; sha256 = Get-QiCutSha256 $file.FullName }
}
$packageManifest = [ordered]@{
    product = 'QiCut'
    schema_version = 1
    version = $version
    target = $rustHost
    profile = 'release'
    binaries = $binaryFiles
    files = @($fileRecords)
}
$json = ConvertTo-Json -InputObject $packageManifest -Depth 8
[IO.File]::WriteAllText((Join-Path $packageRoot 'QiCut-PACKAGE.json'), $json + "`n", [Text.UTF8Encoding]::new($false))

$archivePath = Join-Path $repoRoot 'QiCut-Portable-Windows-x64.zip'
$hashPath = Join-Path $repoRoot 'QiCut-Portable-Windows-x64.sha256'
if ((Test-Path -LiteralPath $archivePath) -or (Test-Path -LiteralPath $hashPath)) {
    throw 'QiCut portable archive or checksum already exists; move it aside before packaging a new release.'
}
Compress-Archive -Path (Join-Path $packageRoot '*') -DestinationPath $archivePath -CompressionLevel Optimal
$archiveHash = Get-QiCutSha256 $archivePath
[IO.File]::WriteAllText($hashPath, "$archiveHash  QiCut-Portable-Windows-x64.zip`n", [Text.UTF8Encoding]::new($false))
Write-Output "QiCut package: $packageRoot"
Write-Output "QiCut archive: $archivePath"
Write-Output "QiCut SHA-256: $archiveHash"
