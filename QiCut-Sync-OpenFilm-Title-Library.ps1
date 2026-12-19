[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OpenFilmLibraryRoot,
    [string]$OutputPath = (Join-Path $PSScriptRoot 'crates\qicut-openfilm\src\QiCut-OpenFilm-Title-Library.json')
)

$ErrorActionPreference = 'Stop'
$OpenFilmLibraryRoot = (Resolve-Path -LiteralPath $OpenFilmLibraryRoot).Path
$OutputPath = [System.IO.Path]::GetFullPath($OutputPath)
$templates = [System.Collections.Generic.List[object]]::new()

function Get-QiCutTitleCategory([string]$Id) {
    if ($Id.StartsWith('title-')) { return 'Titles' }
    if ($Id.StartsWith('lower-')) { return 'Lower thirds' }
    if ($Id.StartsWith('chapter')) { return 'Chapter cards' }
    if ($Id.StartsWith('end-')) { return 'End cards' }
    if ($Id.StartsWith('callout-')) { return 'Callouts' }
    if ($Id.StartsWith('info-')) { return 'Information' }
    if ($Id.StartsWith('social-')) { return 'Social' }
    if ($Id.StartsWith('shop-')) { return 'Commerce' }
    if ($Id.StartsWith('place-')) { return 'Location' }
    if ($Id.StartsWith('fest-')) { return 'Celebrations' }
    if ($Id.StartsWith('chat-')) { return 'Chat' }
    if ($Id.StartsWith('var-')) { return 'Reactions' }
    if ($Id.StartsWith('news-')) { return 'News' }
    return 'More titles'
}

foreach ($directory in Get-ChildItem -LiteralPath $OpenFilmLibraryRoot -Directory | Sort-Object Name) {
    $savedPath = Join-Path $directory.FullName 'saved.json'
    if (-not (Test-Path -LiteralPath $savedPath -PathType Leaf)) { continue }

    if ($directory.Name -notmatch '^[a-z0-9-]{1,96}$') {
        throw "OpenFilm title ID is not safe for a QiCut bundle: $($directory.Name)"
    }
    $saved = [System.IO.File]::ReadAllText($savedPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
    if ($saved.version -ne 2 -or $saved.kind -ne 'clip' -or $null -eq $saved.clip) {
        throw "Unsupported OpenFilm title metadata: $savedPath"
    }
    $durationMs = [long]$saved.durationMs
    if ($durationMs -lt 100 -or $durationMs -gt 3600000) {
        throw "OpenFilm title duration is outside the QiCut bundle limit: $savedPath"
    }

    $sourceName = [string]$saved.clip.src
    if ([string]::IsNullOrWhiteSpace($sourceName) -or [System.IO.Path]::IsPathRooted($sourceName) -or $sourceName.Contains('..')) {
        throw "OpenFilm title source path is not a local file: $savedPath"
    }
    $sourcePath = [System.IO.Path]::GetFullPath((Join-Path (Join-Path $directory.FullName 'files') $sourceName))
    $expectedPrefix = [System.IO.Path]::GetFullPath((Join-Path $directory.FullName 'files')) + [System.IO.Path]::DirectorySeparatorChar
    if (-not $sourcePath.StartsWith($expectedPrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
        [System.IO.Path]::GetExtension($sourcePath) -notin @('.html', '.htm') -or
        -not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
        throw "OpenFilm title source HTML is missing or escapes its package: $savedPath"
    }
    $posterPath = Join-Path $directory.FullName 'poster.jpg'
    if (-not (Test-Path -LiteralPath $posterPath -PathType Leaf)) {
        throw "OpenFilm title poster is missing: $posterPath"
    }

    $html = [System.IO.File]::ReadAllText($sourcePath, [System.Text.Encoding]::UTF8)
    $htmlBytes = [System.Text.Encoding]::UTF8.GetByteCount($html)
    if ($htmlBytes -gt (16MB)) { throw "OpenFilm title HTML exceeds 16 MiB: $sourcePath" }
    $posterBytes = [System.IO.File]::ReadAllBytes($posterPath)
    if ($posterBytes.Length -gt (8MB)) { throw "OpenFilm title poster exceeds 8 MiB: $posterPath" }

    # Bundle the template's referenced local resources (not its preview videos or scripts).
    # This keeps static CSS font/image dependencies available without running page JavaScript.
    $resourcePaths = [System.Collections.Generic.SortedSet[string]]::new([System.StringComparer]::Ordinal)
    $references = [System.Collections.Generic.List[string]]::new()
    foreach ($match in [regex]::Matches($html, '(?is)url\(\s*(["'']?)(.*?)\1\s*\)')) {
        $references.Add([System.Net.WebUtility]::HtmlDecode($match.Groups[2].Value.Trim()))
    }
    foreach ($match in [regex]::Matches($html, '(?is)\bhref\s*=\s*(["''])(.*?)\1')) {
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
            throw "OpenFilm title has an unsafe local resource reference: $reference"
        }
        $resourcePath = [System.IO.Path]::GetFullPath((Join-Path (Split-Path -Parent $sourcePath) $cleanReference))
        $filesPrefix = [System.IO.Path]::GetFullPath((Join-Path $directory.FullName 'files')) + [System.IO.Path]::DirectorySeparatorChar
        if (-not $resourcePath.StartsWith($filesPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw "OpenFilm title resource escapes its package: $reference"
        }
        if (-not (Test-Path -LiteralPath $resourcePath -PathType Leaf)) { continue }
        $relativeResourcePath = [System.IO.Path]::GetRelativePath((Join-Path $directory.FullName 'files'), $resourcePath).Replace('\', '/')
        if ($resourcePaths.Add($relativeResourcePath) -and [System.IO.Path]::GetExtension($resourcePath) -in @('.css', '.scss')) {
            $resourceCss = [System.IO.File]::ReadAllText($resourcePath, [System.Text.Encoding]::UTF8)
            foreach ($nestedMatch in [regex]::Matches($resourceCss, '(?is)url\(\s*(["'']?)(.*?)\1\s*\)')) {
                $nestedReference = [System.Net.WebUtility]::HtmlDecode($nestedMatch.Groups[2].Value.Trim())
                if (-not [string]::IsNullOrWhiteSpace($nestedReference) -and
                    -not $nestedReference.StartsWith('data:', [System.StringComparison]::OrdinalIgnoreCase) -and
                    -not $nestedReference.StartsWith('http:', [System.StringComparison]::OrdinalIgnoreCase) -and
                    -not $nestedReference.StartsWith('https:', [System.StringComparison]::OrdinalIgnoreCase)) {
                    $nestedPath = [System.IO.Path]::GetFullPath((Join-Path (Split-Path -Parent $resourcePath) ($nestedReference -split '[?#]', 2)[0]))
                    if ($nestedPath.StartsWith($filesPrefix, [System.StringComparison]::OrdinalIgnoreCase) -and
                        (Test-Path -LiteralPath $nestedPath -PathType Leaf)) {
                        $resourcePaths.Add([System.IO.Path]::GetRelativePath((Join-Path $directory.FullName 'files'), $nestedPath).Replace('\', '/')) | Out-Null
                    }
                }
            }
        }
    }
    if ($html -match '(?i)url\(\s*["'']?fonts/') {
        $fontFolder = Join-Path (Split-Path -Parent $sourcePath) 'fonts'
        if (Test-Path -LiteralPath $fontFolder -PathType Container) {
            foreach ($fontNotice in Get-ChildItem -LiteralPath $fontFolder -File -Filter '*-OFL.txt') {
                $resourcePaths.Add([System.IO.Path]::GetRelativePath((Join-Path $directory.FullName 'files'), $fontNotice.FullName).Replace('\', '/')) | Out-Null
            }
        }
    }
    $resources = @()
    foreach ($relativeResourcePath in $resourcePaths) {
        $resourcePath = Join-Path (Join-Path $directory.FullName 'files') $relativeResourcePath.Replace('/', '\')
        $resourceBytes = [System.IO.File]::ReadAllBytes($resourcePath)
        if ($resourceBytes.Length -gt (8MB)) { throw "OpenFilm title resource exceeds 8 MiB: $resourcePath" }
        $resources += [ordered]@{ path = $relativeResourcePath; base64 = [Convert]::ToBase64String($resourceBytes) }
    }

    $name = $directory.Name -replace '-', ' '
    if ($html -match '(?is)<title\b[^>]*>(.*?)</title>') {
        $candidate = [System.Net.WebUtility]::HtmlDecode(($Matches[1] -replace '<[^>]+>', ' ')).Trim()
        if (-not [string]::IsNullOrWhiteSpace($candidate)) { $name = $candidate }
    }
    $fields = @()
    $rawFields = $saved.clip.attrs.'data-props'
    if ($rawFields) {
        foreach ($field in ($rawFields | ConvertFrom-Json)) {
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
        category = Get-QiCutTitleCategory $directory.Name
        duration_ms = $durationMs
        source_html = [System.IO.Path]::GetFileName($sourcePath)
        resources = $resources
        editable_fields = $fields
        html = $html
        poster_jpeg_base64 = [Convert]::ToBase64String($posterBytes)
    })
}

if ($templates.Count -eq 0 -or $templates.Count -gt 256) {
    throw "OpenFilm title library count is outside the supported range: $($templates.Count)"
}
$bundle = [ordered]@{
    version = 1
    source = 'OpenFilm packages/openfilm/library/text'
    license = 'CC0-1.0'
    templates = $templates
}
$json = ConvertTo-Json -InputObject $bundle -Depth 16 -Compress
$parent = [System.IO.Path]::GetDirectoryName($OutputPath)
[System.IO.Directory]::CreateDirectory($parent) | Out-Null
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllText($OutputPath, $json, $utf8NoBom)
$output = Get-Item -LiteralPath $OutputPath
if ($output.Length -gt (16MB)) { throw "Generated QiCut title bundle exceeds 16 MiB: $($output.Length) bytes" }
Write-Output "QiCut bundled $($templates.Count) OpenFilm CC0 title pages into $($output.FullName) ($($output.Length) bytes)."
