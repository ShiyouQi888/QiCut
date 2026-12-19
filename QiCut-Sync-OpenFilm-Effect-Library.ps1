[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OpenFilmLibraryRoot,
    [string]$OutputPath = (Join-Path $PSScriptRoot 'crates\qicut-openfilm\src\QiCut-OpenFilm-Effect-Library.json')
)

$ErrorActionPreference = 'Stop'
$OpenFilmLibraryRoot = (Resolve-Path -LiteralPath $OpenFilmLibraryRoot).Path
$OutputPath = [System.IO.Path]::GetFullPath($OutputPath)
$templates = [System.Collections.Generic.List[object]]::new()

function Get-QiCutEffectCategory([string]$Id) {
    if ($Id -match 'flare|bloom|glow|light|prism|aurora|rainbow|caustic|bokeh|blush') { return 'Light & lens' }
    if ($Id -match 'snow|rain|storm|leaves|petals|bubbles|smoke|ember|fire|cloud|dust|sparkle|star|balloon|confetti') { return 'Particles & weather' }
    if ($Id -match 'film|grain|scan|vhs|dv-|camcorder|letterbox|polaroid|sepia|scratch') { return 'Film & texture' }
    if ($Id -match 'comic|doodle|frame|panel|phone|guide|border') { return 'Frames & graphics' }
    if ($Id -match 'impact|shock|dizzy|emotion|heartbeat|glitch|flash|focus|halftone') { return 'Motion & impact' }
    return 'Atmosphere'
}

foreach ($directory in Get-ChildItem -LiteralPath $OpenFilmLibraryRoot -Directory | Sort-Object Name) {
    $savedPath = Join-Path $directory.FullName 'saved.json'
    if (-not (Test-Path -LiteralPath $savedPath -PathType Leaf)) { continue }
    if ($directory.Name -notmatch '^[a-z0-9-]{1,96}$') {
        throw "OpenFilm effect ID is not safe for a QiCut bundle: $($directory.Name)"
    }

    $saved = [System.IO.File]::ReadAllText($savedPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
    if ($saved.version -ne 2 -or $saved.kind -ne 'clip' -or $null -eq $saved.clip) {
        throw "Unsupported OpenFilm effect metadata: $savedPath"
    }
    $durationMs = [long]$saved.durationMs
    if ($durationMs -lt 100 -or $durationMs -gt 3600000) {
        throw "OpenFilm effect duration is outside the QiCut bundle limit: $savedPath"
    }

    $sourceName = [string]$saved.clip.src
    if ([string]::IsNullOrWhiteSpace($sourceName) -or [System.IO.Path]::IsPathRooted($sourceName) -or $sourceName.Contains('..')) {
        throw "OpenFilm effect source path is not a local file: $savedPath"
    }
    $sourcePath = [System.IO.Path]::GetFullPath((Join-Path (Join-Path $directory.FullName 'files') $sourceName))
    $expectedPrefix = [System.IO.Path]::GetFullPath((Join-Path $directory.FullName 'files')) + [System.IO.Path]::DirectorySeparatorChar
    if (-not $sourcePath.StartsWith($expectedPrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
        [System.IO.Path]::GetExtension($sourcePath) -notin @('.html', '.htm') -or
        -not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
        throw "OpenFilm effect source HTML is missing or escapes its package: $savedPath"
    }
    $posterPath = Join-Path $directory.FullName 'poster.jpg'
    if (-not (Test-Path -LiteralPath $posterPath -PathType Leaf)) {
        throw "OpenFilm effect poster is missing: $posterPath"
    }

    $html = [System.IO.File]::ReadAllText($sourcePath, [System.Text.Encoding]::UTF8)
    if ([System.Text.Encoding]::UTF8.GetByteCount($html) -gt (16MB)) {
        throw "OpenFilm effect HTML exceeds 16 MiB: $sourcePath"
    }
    $posterBytes = [System.IO.File]::ReadAllBytes($posterPath)
    if ($posterBytes.Length -gt (8MB)) { throw "OpenFilm effect poster exceeds 8 MiB: $posterPath" }

    # Bundle only source-referenced files. Preview videos are intentionally excluded.
    $resourcePaths = [System.Collections.Generic.SortedSet[string]]::new([System.StringComparer]::Ordinal)
    $references = [System.Collections.Generic.List[string]]::new()
    foreach ($match in [regex]::Matches($html, '(?is)url\(\s*(["'']?)(.*?)\1\s*\)')) {
        $references.Add([System.Net.WebUtility]::HtmlDecode($match.Groups[2].Value.Trim()))
    }
    foreach ($match in [regex]::Matches($html, '(?is)\b(?:src|href)\s*=\s*(["''])(.*?)\1')) {
        $references.Add([System.Net.WebUtility]::HtmlDecode($match.Groups[2].Value.Trim()))
    }
    for ($cursor = 0; $cursor -lt $references.Count; $cursor++) {
        $reference = $references[$cursor]
        if ([string]::IsNullOrWhiteSpace($reference) -or $reference.StartsWith('#') -or
            $reference.StartsWith('data:', [System.StringComparison]::OrdinalIgnoreCase) -or
            $reference.StartsWith('http:', [System.StringComparison]::OrdinalIgnoreCase) -or
            $reference.StartsWith('https:', [System.StringComparison]::OrdinalIgnoreCase) -or
            $reference.StartsWith('blob:', [System.StringComparison]::OrdinalIgnoreCase) -or
            $reference.StartsWith('javascript:', [System.StringComparison]::OrdinalIgnoreCase)) { continue }
        $cleanReference = ($reference -split '[?#]', 2)[0].Replace('/', '\')
        if ([string]::IsNullOrWhiteSpace($cleanReference) -or $cleanReference.Contains('..') -or
            $cleanReference.Contains(':') -or [System.IO.Path]::IsPathRooted($cleanReference)) {
            throw "OpenFilm effect has an unsafe local resource reference: $reference"
        }
        $resourcePath = [System.IO.Path]::GetFullPath((Join-Path (Split-Path -Parent $sourcePath) $cleanReference))
        $filesPrefix = [System.IO.Path]::GetFullPath((Join-Path $directory.FullName 'files')) + [System.IO.Path]::DirectorySeparatorChar
        if (-not $resourcePath.StartsWith($filesPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw "OpenFilm effect resource escapes its package: $reference"
        }
        if (-not (Test-Path -LiteralPath $resourcePath -PathType Leaf)) {
            throw "OpenFilm effect resource is missing: $reference"
        }
        $resourcePaths.Add([System.IO.Path]::GetRelativePath((Join-Path $directory.FullName 'files'), $resourcePath).Replace('\', '/')) | Out-Null
    }
    $resources = @()
    $resourceTotalBytes = 0
    $resourceQueue = [System.Collections.Generic.Queue[string]]::new()
    foreach ($relativeResourcePath in $resourcePaths) { $resourceQueue.Enqueue($relativeResourcePath) }
    $processedResourcePaths = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    while ($resourceQueue.Count -gt 0) {
        $relativeResourcePath = $resourceQueue.Dequeue()
        if (-not $processedResourcePaths.Add($relativeResourcePath)) { continue }
        $resourcePath = Join-Path (Join-Path $directory.FullName 'files') $relativeResourcePath.Replace('/', '\')
        $resourceBytes = [System.IO.File]::ReadAllBytes($resourcePath)
        $resourceTotalBytes += $resourceBytes.Length
        if ($resourceBytes.Length -gt (8MB) -or $resourceTotalBytes -gt (16MB)) {
            throw "OpenFilm effect resources exceed the QiCut bundle limits: $resourcePath"
        }
        $resources += [ordered]@{ path = $relativeResourcePath; base64 = [Convert]::ToBase64String($resourceBytes) }
        if ([System.IO.Path]::GetExtension($resourcePath) -in @('.css', '.scss')) {
            $resourceCss = [System.IO.File]::ReadAllText($resourcePath, [System.Text.Encoding]::UTF8)
            foreach ($nestedMatch in [regex]::Matches($resourceCss, '(?is)url\(\s*(["'']?)(.*?)\1\s*\)')) {
                $nestedReference = [System.Net.WebUtility]::HtmlDecode($nestedMatch.Groups[2].Value.Trim())
                if ([string]::IsNullOrWhiteSpace($nestedReference) -or $nestedReference.StartsWith('data:', [System.StringComparison]::OrdinalIgnoreCase) -or $nestedReference.StartsWith('http:', [System.StringComparison]::OrdinalIgnoreCase) -or $nestedReference.StartsWith('https:', [System.StringComparison]::OrdinalIgnoreCase)) { continue }
                $nestedPath = [System.IO.Path]::GetFullPath((Join-Path (Split-Path -Parent $resourcePath) ($nestedReference -split '[?#]', 2)[0]))
                if (-not $nestedPath.StartsWith($filesPrefix, [System.StringComparison]::OrdinalIgnoreCase)) { throw "OpenFilm effect nested resource escapes its package: $nestedReference" }
                if (Test-Path -LiteralPath $nestedPath -PathType Leaf) {
                    $nestedRelativePath = [System.IO.Path]::GetRelativePath((Join-Path $directory.FullName 'files'), $nestedPath).Replace('\', '/')
                    if ($resourcePaths.Add($nestedRelativePath)) {
                        $resourceQueue.Enqueue($nestedRelativePath)
                    }
                }
            }
        }
    }

    $name = $directory.Name -replace '-', ' '
    if ($html -match '(?is)<title\b[^>]*>(.*?)</title>') {
        $candidate = [System.Net.WebUtility]::HtmlDecode(($Matches[1] -replace '<[^>]+>', ' ')).Trim()
        if (-not [string]::IsNullOrWhiteSpace($candidate)) { $name = $candidate }
    }
    $fields = @()
    if ($saved.clip.attrs.'data-props') {
        foreach ($field in ($saved.clip.attrs.'data-props' | ConvertFrom-Json)) {
            if ($field.type -notin @('text', 'var')) { continue }
            $fields += [ordered]@{
                name = [string]$field.name
                kind = [string]$field.type
                selector = if ($field.at) { [string]$field.at } else { $null }
                css_variable = if ($field.var) { [string]$field.var } else { $null }
            }
        }
    }

    $templates.Add([ordered]@{
        id = $directory.Name
        name = $name
        category = Get-QiCutEffectCategory $directory.Name
        duration_ms = $durationMs
        source_html = [System.IO.Path]::GetFileName($sourcePath)
        resources = $resources
        editable_fields = $fields
        html = $html
        poster_jpeg_base64 = [Convert]::ToBase64String($posterBytes)
    })
}

if ($templates.Count -eq 0 -or $templates.Count -gt 256) {
    throw "OpenFilm effect library count is outside the supported range: $($templates.Count)"
}
$bundle = [ordered]@{
    version = 1
    source = 'OpenFilm packages/openfilm/library/effects'
    license = 'CC0-1.0'
    templates = $templates
}
$json = ConvertTo-Json -InputObject $bundle -Depth 16 -Compress
$parent = [System.IO.Path]::GetDirectoryName($OutputPath)
[System.IO.Directory]::CreateDirectory($parent) | Out-Null
[System.IO.File]::WriteAllText($OutputPath, $json, [System.Text.UTF8Encoding]::new($false))
$output = Get-Item -LiteralPath $OutputPath
if ($output.Length -gt (32MB)) { throw "Generated QiCut effect bundle exceeds 32 MiB: $($output.Length) bytes" }
Write-Output "QiCut bundled $($templates.Count) OpenFilm CC0 effect pages into $($output.FullName) ($($output.Length) bytes)."
