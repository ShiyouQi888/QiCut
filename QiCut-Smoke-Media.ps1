<# Run a local QiCut MCP-to-render smoke check with FFmpeg and FFprobe on PATH. #>
param([string]$BinaryDirectory = (Join-Path $PSScriptRoot 'target\debug'))
$ErrorActionPreference = 'Stop'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ('QiCut-Smoke-' + [guid]::NewGuid().ToString('N'))
[System.IO.Directory]::CreateDirectory($root) | Out-Null
Write-Output "QiCut smoke project: $root"
$initializer = Join-Path $BinaryDirectory 'qicut-init.exe'
$cli = Join-Path $BinaryDirectory 'qicut.exe'
$mcp = Join-Path $BinaryDirectory 'qicut-mcp.exe'
& $initializer --project-dir $root --name 'QiCut media smoke'
if ($LASTEXITCODE -ne 0) { throw 'Project initialization failed' }
$media = Join-Path $root 'QiCut-smoke.mp4'
& ffmpeg -v error -f lavfi -i 'color=c=blue:s=320x180:r=30:d=1' -c:v libx264 -pix_fmt yuv420p $media
if ($LASTEXITCODE -ne 0) { throw 'FFmpeg fixture creation failed' }
$audio = Join-Path $root 'QiCut-tone.wav'
& ffmpeg -v error -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=1' -c:a pcm_s16le $audio
if ($LASTEXITCODE -ne 0) { throw 'FFmpeg audio fixture creation failed' }
$manifest = Join-Path $root 'QiCut.project.json'
$project = Get-Content -LiteralPath $manifest -Raw -Encoding utf8 | ConvertFrom-Json
$start = [System.Diagnostics.ProcessStartInfo]::new($mcp)
$start.ArgumentList.Add('--project')
$start.ArgumentList.Add($manifest)
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.CreateNoWindow = $true
$process = [System.Diagnostics.Process]::Start($start)
$stderr = $process.StandardError.ReadToEndAsync()
$script:requestId = 0
function Invoke-QiCutRpc($method, $parameters) {
    $script:requestId++
    $id = $script:requestId
    $request = @{ jsonrpc = '2.0'; id = $id; method = $method; params = $parameters }
    $process.StandardInput.WriteLine(($request | ConvertTo-Json -Depth 30 -Compress))
    $process.StandardInput.Flush()
    while ($true) {
        $lineTask = $process.StandardOutput.ReadLineAsync()
        if (-not $lineTask.Wait(120000)) { throw 'MCP request timed out' }
        if ($null -eq $lineTask.Result) { throw 'MCP process exited' }
        $response = $lineTask.Result | ConvertFrom-Json -AsHashtable
        if ($response.id -eq $id) {
            if ($response.error) { throw "MCP protocol error: $($response.error | ConvertTo-Json -Compress)" }
            return $response.result
        }
    }
}
function Invoke-QiCutTool($name, $arguments) {
    $arguments.project_id = $project.project_id
    $result = Invoke-QiCutRpc 'tools/call' @{ name = $name; arguments = $arguments }
    if ($result.isError -or ($result.structuredContent.ContainsKey('ok') -and -not $result.structuredContent.ok)) { throw "$name failed: $($result.structuredContent | ConvertTo-Json -Depth 10 -Compress)" }
    Write-Output "$name succeeded"
}
try {
    $null = Invoke-QiCutRpc 'initialize' @{ protocolVersion = '2024-11-05'; capabilities = @{}; clientInfo = @{ name = 'qicut-smoke'; version = '1' } }
    $process.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    $process.StandardInput.Flush()
    Invoke-QiCutTool 'asset.register' @{ expected_revision = 0; operation_id = 'smoke-register'; asset_id = 'blue'; relative_path = 'QiCut-smoke.mp4'; kind = 'video'; duration_us = 1000000 }
    Invoke-QiCutTool 'sequence.create' @{ expected_revision = 1; operation_id = 'smoke-sequence'; sequence_id = 'small'; name = 'Small'; width = 320; height = 180; frame_rate = @{ numerator = 30; denominator = 1 }; audio_sample_rate = 48000 }
    Invoke-QiCutTool 'track.create' @{ expected_revision = 2; operation_id = 'smoke-track'; sequence_id = 'small'; track_id = 'small-video'; name = 'Video'; kind = 'video' }
    Invoke-QiCutTool 'clip.add' @{ expected_revision = 3; operation_id = 'smoke-clip'; sequence_id = 'small'; track_id = 'small-video'; clip_id = 'blue-clip'; source = @{ kind = 'asset'; asset_id = 'blue' }; start_us = 0; source_in_us = 0; source_out_us = 1000000; playback_rate = @{ numerator = 1; denominator = 1 } }
    Invoke-QiCutTool 'asset.register' @{ expected_revision = 4; operation_id = 'smoke-register-audio'; asset_id = 'tone'; relative_path = 'QiCut-tone.wav'; kind = 'audio'; duration_us = 1000000 }
    Invoke-QiCutTool 'track.create' @{ expected_revision = 5; operation_id = 'smoke-audio-track'; sequence_id = 'small'; track_id = 'small-audio'; name = 'Audio'; kind = 'audio' }
    Invoke-QiCutTool 'clip.add' @{ expected_revision = 6; operation_id = 'smoke-audio-clip'; sequence_id = 'small'; track_id = 'small-audio'; clip_id = 'tone-clip'; source = @{ kind = 'asset'; asset_id = 'tone' }; start_us = 0; source_in_us = 0; source_out_us = 1000000; playback_rate = @{ numerator = 1; denominator = 1 } }
    Invoke-QiCutTool 'clip.set_keyframes' @{ expected_revision = 7; operation_id = 'smoke-opacity'; clip_id = 'blue-clip'; property = 'opacity'; keyframes = @(@{ at_us = 0; value = @{ kind = 'scalar'; value = 0.25 }; easing = 'linear' }, @{ at_us = 500000; value = @{ kind = 'scalar'; value = 1.0 }; easing = 'linear' }) }
    Invoke-QiCutTool 'clip.set_visual_fades' @{ expected_revision = 8; operation_id = 'smoke-fade'; clip_id = 'blue-clip'; fade_in_us = 100000; fade_out_us = 100000 }
    Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = 9; sequence_id = 'small'; time_us = 0; output_name = 'QiCut-faded.png'; overwrite = $false }
    Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = 9; sequence_id = 'small'; time_us = 500000; output_name = 'QiCut-smoke.png'; overwrite = $false }
    if (-not (Test-Path -LiteralPath (Join-Path $root 'exports\QiCut-smoke.png'))) { throw 'Preview output missing' }
    & $cli render --project $manifest --sequence-id small --output-name 'QiCut-smoke-render.mp4'
    if ($LASTEXITCODE -ne 0) { throw 'Video export failed' }
    $probe = & ffprobe -v error -show_streams -of json (Join-Path $root 'exports\QiCut-smoke-render.mp4') | ConvertFrom-Json
    $videoStream = $probe.streams | Where-Object codec_type -eq 'video' | Select-Object -First 1
    $audioStream = $probe.streams | Where-Object codec_type -eq 'audio' | Select-Object -First 1
    if ($LASTEXITCODE -ne 0 -or $videoStream.codec_name -ne 'h264' -or $videoStream.width -ne 320 -or $videoStream.height -ne 180 -or $audioStream.codec_name -ne 'aac') { throw 'Export stream validation failed' }
    $pixels = Join-Path $root 'QiCut-preview.rgb'
    & ffmpeg -v error -i (Join-Path $root 'exports\QiCut-smoke.png') -frames:v 1 -f rawvideo -pix_fmt rgb24 $pixels
    if ($LASTEXITCODE -ne 0) { throw 'Preview pixel decoding failed' }
    $rgb = [System.IO.File]::ReadAllBytes($pixels)
    $center = (90 * 320 + 160) * 3
    if ($rgb.Length -ne (320 * 180 * 3) -or $rgb[$center + 2] -lt 200 -or $rgb[$center] -gt 40) { throw 'Preview color validation failed' }
    $fadedPixels = Join-Path $root 'QiCut-faded.rgb'
    & ffmpeg -v error -i (Join-Path $root 'exports\QiCut-faded.png') -frames:v 1 -f rawvideo -pix_fmt rgb24 $fadedPixels
    if ($LASTEXITCODE -ne 0) { throw 'Faded preview decoding failed' }
    $faded = [System.IO.File]::ReadAllBytes($fadedPixels)
    if ($faded[$center + 2] -ge ($rgb[$center + 2] - 50)) { throw 'Opacity animation did not affect preview' }
    $pcm = Join-Path $root 'QiCut-mix.pcm'
    & ffmpeg -v error -i (Join-Path $root 'exports\QiCut-smoke-render.mp4') -map 0:a:0 -ac 1 -ar 48000 -f s16le $pcm
    if ($LASTEXITCODE -ne 0) { throw 'Audio decoding failed' }
    $samples = [System.IO.File]::ReadAllBytes($pcm)
    $peak = 0
    for ($i = 0; $i + 1 -lt $samples.Length; $i += 2) {
        $peak = [Math]::Max($peak, [Math]::Abs([int][BitConverter]::ToInt16($samples, $i)))
    }
    if ($peak -lt 100) { throw 'Export audio is silent' }
    Invoke-QiCutTool 'clip.set_keyframes' @{ expected_revision = 9; operation_id = 'smoke-brightness'; clip_id = 'blue-clip'; property = 'filter_brightness'; keyframes = @(@{ at_us = 200000; value = @{ kind = 'scalar'; value = 0.0 }; easing = 'linear' }, @{ at_us = 500000; value = @{ kind = 'scalar'; value = 1.0 }; easing = 'linear' }) }
    Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = 10; sequence_id = 'small'; time_us = 200000; output_name = 'QiCut-dark.png'; overwrite = $false }
    Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = 10; sequence_id = 'small'; time_us = 500000; output_name = 'QiCut-bright.png'; overwrite = $false }
    Invoke-QiCutTool 'clip.set_mask' @{ expected_revision = 10; operation_id = 'smoke-mask'; clip_id = 'blue-clip'; mask = @{ shape = 'rect'; x_percent = 50; y_percent = 50; width_percent = 30; height_percent = 60 } }
    Invoke-QiCutTool 'clip.set_keyframes' @{ expected_revision = 11; operation_id = 'smoke-mask-position'; clip_id = 'blue-clip'; property = 'mask_position'; keyframes = @(@{ at_us = 0; value = @{ kind = 'vector2'; x = 50; y = 50 }; easing = 'linear' }, @{ at_us = 500000; value = @{ kind = 'vector2'; x = 95; y = 50 }; easing = 'linear' }) }
    Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = 12; sequence_id = 'small'; time_us = 500000; output_name = 'QiCut-masked.png'; overwrite = $false }
    $signals = @{}
    foreach ($name in @('dark', 'bright', 'masked')) {
        $raw = Join-Path $root "QiCut-$name.rgb"
        & ffmpeg -v error -i (Join-Path $root "exports\QiCut-$name.png") -frames:v 1 -f rawvideo -pix_fmt rgb24 $raw
        if ($LASTEXITCODE -ne 0) { throw "Cannot decode $name preview" }
        $signals[$name] = ([System.IO.File]::ReadAllBytes($raw))[$center + 2]
    }
    if ($signals.dark -gt 30 -or $signals.bright -lt 200 -or $signals.masked -gt 30) { throw "Animated filter or mask validation failed: $($signals | ConvertTo-Json -Compress)" }
    $pluginManifest = @{
        title = @{ en = 'QiCut smoke looks' }
        native_workbench = @{ version = 1; actions = @(
            @{ id = 'warm'; title = 'Warm'; effects = @(@{ kind = 'sepia'; amount = 0.3 }) }
        ) }
    } | ConvertTo-Json -Depth 12 -Compress
    Invoke-QiCutTool 'plugin.install' @{ plugin_id = 'smoke-look'; manifest_json = $pluginManifest }
    Invoke-QiCutTool 'plugin.workbench_apply' @{ expected_revision = 12; operation_id = 'smoke-plugin-action'; plugin_id = 'smoke-look'; action_id = 'warm'; clip_id = 'blue-clip' }
    Invoke-QiCutTool 'plugin.workbench_apply' @{ expected_revision = 12; operation_id = 'smoke-plugin-action'; plugin_id = 'smoke-look'; action_id = 'warm'; clip_id = 'blue-clip' }
    $updated = Get-Content -LiteralPath $manifest -Raw -Encoding utf8 | ConvertFrom-Json
    if ($updated.revision -ne 13) { throw 'Plugin action was not idempotent' }
    $redMedia = Join-Path $root 'QiCut-red.mp4'
    & ffmpeg -v error -f lavfi -i 'color=c=red:s=320x180:r=30:d=1' -c:v libx264 -pix_fmt yuv420p $redMedia
    if ($LASTEXITCODE -ne 0) { throw 'Red fixture creation failed' }
    Invoke-QiCutTool 'clip.keyframe.remove' @{ expected_revision = 13; operation_id = 'smoke-remove-mask-key-1'; clip_id = 'blue-clip'; property = 'mask_position'; at_us = 0 }
    Invoke-QiCutTool 'clip.keyframe.remove' @{ expected_revision = 14; operation_id = 'smoke-remove-mask-key-2'; clip_id = 'blue-clip'; property = 'mask_position'; at_us = 500000 }
    Invoke-QiCutTool 'clip.set_mask' @{ expected_revision = 15; operation_id = 'smoke-clear-mask'; clip_id = 'blue-clip'; mask = $null }
    Invoke-QiCutTool 'clip.set_effects' @{ expected_revision = 16; operation_id = 'smoke-clear-effects'; clip_id = 'blue-clip'; effects = @() }
    Invoke-QiCutTool 'asset.register' @{ expected_revision = 17; operation_id = 'smoke-red-asset'; asset_id = 'red'; relative_path = 'QiCut-red.mp4'; kind = 'video'; duration_us = 1000000 }
    Invoke-QiCutTool 'track.create' @{ expected_revision = 18; operation_id = 'smoke-overlay'; sequence_id = 'small'; track_id = 'overlay'; name = 'Overlay'; kind = 'overlay'; index = 0 }
    Invoke-QiCutTool 'clip.add' @{ expected_revision = 19; operation_id = 'smoke-red-clip'; sequence_id = 'small'; track_id = 'overlay'; clip_id = 'red-clip'; source = @{ kind = 'asset'; asset_id = 'red' }; start_us = 0; source_in_us = 0; source_out_us = 1000000; playback_rate = @{ numerator = 1; denominator = 1 } }
    $revision = 20
    foreach ($mode in @('normal', 'multiply', 'screen', 'overlay', 'darken', 'lighten', 'plus-lighter', 'color-dodge', 'color-burn', 'soft-light', 'hard-light', 'difference', 'exclusion', 'hue', 'saturation', 'color', 'luminosity')) {
        Invoke-QiCutTool 'clip.set_blend_mode' @{ expected_revision = $revision; operation_id = "smoke-blend-$mode"; clip_id = 'red-clip'; blend_mode = $mode }
        $revision++
        Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = $revision; sequence_id = 'small'; time_us = 500000; output_name = "QiCut-blend-$mode.png"; overwrite = $false }
        $raw = Join-Path $root "QiCut-blend-$mode.rgb"
        & ffmpeg -v error -i (Join-Path $root "exports\QiCut-blend-$mode.png") -frames:v 1 -f rawvideo -pix_fmt rgb24 $raw
        if ($LASTEXITCODE -ne 0) { throw "Cannot decode $mode blend" }
        $blendPixels = [System.IO.File]::ReadAllBytes($raw)
        $signals[$mode] = @($blendPixels[$center], $blendPixels[$center + 1], $blendPixels[$center + 2])
    }
    if ($signals.normal[0] -lt 200 -or $signals.multiply[0] -gt 40 -or $signals.multiply[2] -gt 40 -or $signals.screen[0] -lt 200 -or $signals.screen[2] -lt 200) {
        throw "Blend pixel validation failed: $($signals | ConvertTo-Json -Compress)"
    }
    if ($signals.hue[0] -lt 80 -or $signals.hue[0] -le $signals.hue[2] -or $signals.saturation[2] -lt 180 -or $signals.luminosity[2] -lt 180) {
        throw "Nonseparable blend validation failed: $($signals | ConvertTo-Json -Compress)"
    }
    Invoke-QiCutTool 'clip.set_keyframes' @{ expected_revision = $revision; operation_id = 'smoke-red-opacity'; clip_id = 'red-clip'; property = 'opacity'; keyframes = @(@{ at_us = 0; value = @{ kind = 'scalar'; value = 0.5 }; easing = 'linear' }) }
    $revision++
    foreach ($mode in @('normal', 'multiply', 'screen', 'plus-lighter')) {
        Invoke-QiCutTool 'clip.set_blend_mode' @{ expected_revision = $revision; operation_id = "smoke-half-$mode"; clip_id = 'red-clip'; blend_mode = $mode }
        $revision++
        Invoke-QiCutTool 'preview.render_frame' @{ expected_revision = $revision; sequence_id = 'small'; time_us = 500000; output_name = "QiCut-half-$mode.png"; overwrite = $false }
        $raw = Join-Path $root "QiCut-half-$mode.rgb"
        & ffmpeg -v error -i (Join-Path $root "exports\QiCut-half-$mode.png") -frames:v 1 -f rawvideo -pix_fmt rgb24 $raw
        if ($LASTEXITCODE -ne 0) { throw "Cannot decode half-opacity $mode blend" }
        $blendPixels = [System.IO.File]::ReadAllBytes($raw)
        $signals["half-$mode"] = @($blendPixels[$center], $blendPixels[$center + 1], $blendPixels[$center + 2])
    }
    if ($signals['half-normal'][0] -lt 100 -or $signals['half-normal'][0] -gt 155 -or $signals['half-normal'][2] -lt 100 -or $signals['half-normal'][2] -gt 155) {
        throw "Half-opacity normal blend validation failed: $($signals | ConvertTo-Json -Compress)"
    }
    if ($signals['half-multiply'][0] -gt 40 -or $signals['half-multiply'][2] -lt 100 -or $signals['half-multiply'][2] -gt 155 -or $signals['half-screen'][0] -lt 100 -or $signals['half-screen'][0] -gt 155 -or $signals['half-screen'][2] -lt 200 -or $signals['half-plus-lighter'][0] -lt 100 -or $signals['half-plus-lighter'][0] -gt 155 -or $signals['half-plus-lighter'][2] -lt 200) {
        throw "Half-opacity blend validation failed: $($signals | ConvertTo-Json -Compress)"
    }
    $lookResponse = Invoke-QiCutRpc 'tools/call' @{ name = 'preview.sequence_look'; arguments = @{ project_id = $project.project_id; expected_revision = $revision; sequence_id = 'small'; time_us = @(0, 500000, 900000); count = 3; output_name = 'QiCut-sequence-look.png'; overwrite = $false; verify_repeat = $true; measure_audio = $true } }
    if (-not $lookResponse.structuredContent.ok -or -not $lookResponse.structuredContent.data.repeat_check.identical) { throw "Sequence repeat check failed: $($lookResponse.structuredContent | ConvertTo-Json -Depth 10 -Compress)" }
    if ($null -eq $lookResponse.structuredContent.data.audio_measurement.measurement.integrated_lufs) { throw 'Sequence look did not measure audio loudness' }
    $watchResponse = Invoke-QiCutRpc 'tools/call' @{ name = 'preview.sequence_watch'; arguments = @{ project_id = $project.project_id; expected_revision = $revision; sequence_id = 'small' } }
    if (-not $watchResponse.structuredContent.ok -or $watchResponse.structuredContent.data.frames -lt 29) { throw "Sequence watch failed: $($watchResponse.structuredContent | ConvertTo-Json -Depth 10 -Compress)" }
    $look = [System.IO.File]::ReadAllBytes((Join-Path $root 'exports\QiCut-sequence-look.png'))
    if ($look.Length -lt 100 -or $look[0] -ne 137 -or $look[1] -ne 80) { throw 'Sequence look did not produce a PNG' }
    Write-Output 'QiCut media smoke check passed'
} finally {
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
}
