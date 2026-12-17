<# Validate the repository's OpenFilm benchmark timeline with locally generated media. #>
param(
    [string]$FixtureDirectory = (Join-Path (Split-Path $PSScriptRoot -Parent) 'openfilm-main\apps\desktop\bench\fixture'),
    [string]$BinaryDirectory = (Join-Path $PSScriptRoot 'target\debug'),
    [switch]$Preview,
    [switch]$Render
)
$ErrorActionPreference = 'Stop'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ('QiCut-OpenFilm-Smoke-' + [guid]::NewGuid().ToString('N'))
[System.IO.Directory]::CreateDirectory((Join-Path $root 'assets')) | Out-Null
[System.IO.Directory]::CreateDirectory((Join-Path $root 'scenes')) | Out-Null
Copy-Item -LiteralPath (Join-Path $FixtureDirectory 'film.html') -Destination $root
foreach ($name in @('title.html', 'third.html', 'sparks.html')) {
    Copy-Item -LiteralPath (Join-Path $FixtureDirectory "scenes\$name") -Destination (Join-Path $root 'scenes')
}
foreach ($spec in @(@('trip.mp4', 'blue'), @('broll.mp4', 'red'))) {
    & ffmpeg -v error -f lavfi -i "color=c=$($spec[1]):s=320x180:r=30:d=30" -c:v libx264 -pix_fmt yuv420p (Join-Path $root "assets\$($spec[0])")
    if ($LASTEXITCODE -ne 0) { throw 'Video fixture generation failed' }
}
& ffmpeg -v error -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=30' -c:a aac (Join-Path $root 'assets\bed.m4a')
if ($LASTEXITCODE -ne 0) { throw 'Audio fixture generation failed' }
& ffmpeg -v error -f lavfi -i 'color=c=white:s=320x180' -frames:v 1 (Join-Path $root 'assets\strip.jpg')
if ($LASTEXITCODE -ne 0) { throw 'Image fixture generation failed' }
$cli = Join-Path $BinaryDirectory 'qicut.exe'
$manifest = Join-Path $root 'QiCut.project.json'
& $cli import-open-film --film (Join-Path $root 'film.html') --project $manifest --project-id 'openfilm-smoke' --name 'OpenFilm benchmark' | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'OpenFilm import failed' }
$project = Get-Content -LiteralPath $manifest -Raw -Encoding utf8 | ConvertFrom-Json
if ($project.assets.Count -lt 3 -or $project.sequences.Count -lt 1) { throw 'Imported project is missing timeline media or sequences' }
$clips = @($project.sequences | ForEach-Object { $_.tracks } | ForEach-Object { $_.clips })
if ($clips.Count -lt 8) { throw 'Imported benchmark is missing timeline clips' }
$third = @($project.compositions | Where-Object name -eq 'scenes/third.html')
if ($third.Count -ne 1) { throw 'Imported benchmark is missing the lower-third composition' }
$layers = @($third[0].layers)
if (-not ($layers | Where-Object name -eq 'km')) { throw 'Lower-third counter is missing' }
if (-not ($layers | Where-Object name -eq 'dot')) { throw 'Lower-third route marker is missing' }
$svg = @($layers | Where-Object { $_.content.kind -eq 'svg' })
if ($svg.Count -lt 1 -or -not ($svg[0].animations | Where-Object property -eq 'stroke_trim_percent')) {
    throw 'Lower-third SVG stroke animation is missing'
}
if (-not ($project.assets | Where-Object relative_path -eq 'assets/strip.jpg')) {
    throw 'Page-relative lower-third image is missing'
}
$title = @($project.compositions | Where-Object name -eq 'scenes/title.html')
$glyphs = @($title[0].layers | Where-Object { $_.name -like 'line · *' })
if ($title.Count -ne 1 -or $glyphs.Count -lt 10) { throw 'Staggered title glyphs are missing' }
foreach ($glyph in $glyphs) {
    foreach ($property in @('position', 'rotation_deg', 'scale', 'opacity')) {
        if (-not ($glyph.animations | Where-Object property -eq $property)) {
            throw "Staggered title glyph is missing $property"
        }
    }
}
$subtitle = @($title[0].layers | Where-Object { $_.name -like 'sub · *' })
if ($subtitle.Count -lt 5 -or -not ($subtitle[0].animations | Where-Object property -eq 'position')) {
    throw 'Animated title subtitle spacing is missing'
}
$sparks = @($project.compositions | Where-Object name -eq 'scenes/sparks.html')
$particles = @($sparks[0].layers | Where-Object { $_.content.kind -eq 'particles' })
if ($sparks.Count -ne 1 -or $particles.Count -ne 1 -or $particles[0].content.field.particles.Count -ne 2000) {
    throw 'Canvas particle field is missing'
}
& $cli validate --project $manifest | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Imported project validation failed' }
if ($Preview -or $Render) {
    $sequenceId = $project.sequences[0].id
    & $cli preview --project $manifest --sequence-id $sequenceId --time-us 7000000 --output-name 'QiCut-import-preview.png' | Out-Null
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $root 'exports\QiCut-import-preview.png'))) { throw 'Imported project preview failed' }
}
if ($Render) {
    & $cli render --project $manifest --sequence-id $sequenceId --from-us 6000000 --to-us 7000000 --scale 0.166667 --output-name 'QiCut-import-render.mp4' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Imported project render failed' }
    $probe = & ffprobe -v error -show_streams -of json (Join-Path $root 'exports\QiCut-import-render.mp4') | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or -not ($probe.streams | Where-Object codec_type -eq 'video')) { throw 'Imported render has no video stream' }
}
Write-Output "OpenFilm benchmark imported and validated at $root"
