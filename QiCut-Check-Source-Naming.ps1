Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$sourceRoots = @('apps', 'crates') | ForEach-Object { Join-Path $repoRoot $_ }
$sourceFiles = foreach ($sourceRoot in $sourceRoots) {
    if (-not (Test-Path -LiteralPath $sourceRoot -PathType Container)) {
        throw "QiCut source root is missing: $sourceRoot"
    }

    Get-ChildItem -LiteralPath $sourceRoot -Recurse -File -Filter '*.rs'
}

$invalidSourceFiles = @($sourceFiles | Where-Object {
    -not $_.BaseName.StartsWith('QiCut', [StringComparison]::Ordinal) -and
    -not $_.BaseName.EndsWith('QiCut', [StringComparison]::Ordinal)
})
if ($invalidSourceFiles.Count -gt 0) {
    $paths = $invalidSourceFiles | ForEach-Object { $_.FullName }
    throw "QiCut Rust source filenames must start or end with QiCut:`n$($paths -join "`n")"
}

$metadataJson = cargo metadata --no-deps --format-version 1
if ($LASTEXITCODE -ne 0) {
    throw 'Cargo could not read the QiCut workspace metadata'
}
$metadata = $metadataJson | ConvertFrom-Json
$invalidPackages = @($metadata.packages | Where-Object {
    -not $_.name.StartsWith('qicut-', [StringComparison]::Ordinal)
})
if ($invalidPackages.Count -gt 0) {
    $names = $invalidPackages | ForEach-Object { $_.name }
    throw "QiCut workspace package names must start with qicut-:`n$($names -join "`n")"
}

Write-Output "QiCut identity check passed for $($sourceFiles.Count) Rust source files and $($metadata.packages.Count) workspace packages."
