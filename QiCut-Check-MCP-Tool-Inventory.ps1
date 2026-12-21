Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$mcpSourcePath = Join-Path $repoRoot 'apps/qicut-mcp/src/QiCutMCP.rs'
if (-not (Test-Path -LiteralPath $mcpSourcePath -PathType Leaf)) {
    throw "QiCut MCP source is missing: $mcpSourcePath"
}

$source = Get-Content -LiteralPath $mcpSourcePath -Raw
$toolAttributes = [regex]::Matches($source, '(?s)#\[tool\((.*?)\)\]')
$registeredNames = foreach ($attribute in $toolAttributes) {
    $name = [regex]::Match($attribute.Groups[1].Value, '\bname\s*=\s*"([^"]+)"')
    if (-not $name.Success) {
        throw 'A QiCut MCP tool attribute has no registered name.'
    }
    $name.Groups[1].Value
}

$availableMatch = [regex]::Match($source, '(?s)"available"\s*:\s*\[(.*?)\]')
if (-not $availableMatch.Success) {
    throw 'QiCut engine.capabilities.available was not found.'
}
if ([regex]::IsMatch($source, '\bavailable\s*\.\s*extend\s*\(')) {
    throw 'QiCut engine.capabilities.available must use one inventory; dynamic appends can duplicate registered tools.'
}
$advertisedNames = [regex]::Matches($availableMatch.Groups[1].Value, '"([^"]+)"') |
    ForEach-Object { $_.Groups[1].Value }

$registeredGroups = @($registeredNames | Group-Object)
$advertisedGroups = @($advertisedNames | Group-Object)
$duplicateRegistered = @($registeredGroups | Where-Object Count -gt 1)
$duplicateAdvertised = @($advertisedGroups | Where-Object Count -gt 1)
$registeredSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
$advertisedSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
foreach ($name in $registeredNames) { [void]$registeredSet.Add($name) }
foreach ($name in $advertisedNames) { [void]$advertisedSet.Add($name) }
$missing = @($registeredNames | Where-Object { -not $advertisedSet.Contains($_) } | Sort-Object -Unique)
$stale = @($advertisedNames | Where-Object { -not $registeredSet.Contains($_) } | Sort-Object -Unique)

if ($duplicateRegistered.Count -gt 0 -or $duplicateAdvertised.Count -gt 0 -or $missing.Count -gt 0 -or $stale.Count -gt 0) {
    if ($duplicateRegistered.Count -gt 0) {
        Write-Output ('Duplicate registered tools: ' + (($duplicateRegistered | ForEach-Object Name) -join ', '))
    }
    if ($duplicateAdvertised.Count -gt 0) {
        Write-Output ('Duplicate advertised tools: ' + (($duplicateAdvertised | ForEach-Object Name) -join ', '))
    }
    if ($missing.Count -gt 0) {
        Write-Output ('Missing from engine.capabilities.available: ' + ($missing -join ', '))
    }
    if ($stale.Count -gt 0) {
        Write-Output ('Not registered by QiCut MCP: ' + ($stale -join ', '))
    }
    throw 'QiCut MCP registered tools and engine.capabilities.available are out of sync.'
}

Write-Output "QiCut MCP capability inventory matches all $($registeredSet.Count) registered tools."
