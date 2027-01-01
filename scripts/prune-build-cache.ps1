[CmdletBinding()]
param(
    [string]$Repository = (Split-Path -Parent $PSScriptRoot),
    [switch]$IncludeIncremental,
    [switch]$Apply,
    [string]$Report
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Repository).Path.TrimEnd('\', '/')
$separator = [IO.Path]::DirectorySeparatorChar
$prefix = $root + $separator
if ($Apply -and (Get-Process -Name cargo,rustc,cl,link,ninja,cmake -ErrorAction SilentlyContinue)) {
    throw 'A compiler or build process is running. Finish builds before pruning their caches.'
}

function Assert-LocalDirectory([string]$Path) {
    $full = [IO.Path]::GetFullPath($Path)
    if (!$full.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Path escapes the repository: $full"
    }
    $cursor = Get-Item -LiteralPath $full
    while ($cursor.FullName -ne $root) {
        if ($cursor.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Refusing to follow a reparse point: $($cursor.FullName)"
        }
        $cursor = $cursor.Parent
    }
    return $full
}

$candidates = [Collections.Generic.List[object]]::new()
function Add-Candidate([string]$Path, [string]$Reason) {
    $full = Assert-LocalDirectory $Path
    $files = @(Get-ChildItem -LiteralPath $full -Recurse -Force -File)
    $links = @(Get-ChildItem -LiteralPath $full -Recurse -Force -Attributes ReparsePoint)
    if ($links.Count) { throw "Refusing a cache containing reparse points: $full" }
    $candidates.Add([pscustomobject]@{
        path = [IO.Path]::GetRelativePath($root, $full).Replace('\', '/')
        bytes = [long](($files | Measure-Object Length -Sum).Sum)
        files = $files.Count
        reason = $Reason
    })
}

# Corrosion used to allocate one target directory per imported crate. The
# aggregate workspace now shares one directory, leaving the old ones orphaned.
foreach ($build in @(Get-ChildItem -LiteralPath $root -Directory -Filter 'build*')) {
    $ninja = Join-Path $build.FullName 'build.ninja'
    $cargo = Join-Path $build.FullName 'cargo'
    if (!(Test-Path -LiteralPath $ninja) -or !(Test-Path -LiteralPath $cargo)) { continue }
    $references = [string]::Join([Environment]::NewLine, @(Get-ChildItem -LiteralPath $build.FullName -Filter '*.ninja' -Recurse -File | ForEach-Object {
        [IO.File]::ReadAllText($_.FullName)
    }))
    $cache = Join-Path $build.FullName 'CMakeCache.txt'
    if (Test-Path -LiteralPath $cache) { $references += [IO.File]::ReadAllText($cache) }
    foreach ($directory in @(Get-ChildItem -LiteralPath $cargo -Directory)) {
        if ($directory.Name -notmatch '^[a-z][a-z0-9-]*_[0-9a-f]{5}$') { continue }
        if ($references.Contains($directory.Name)) { continue }
        Add-Candidate $directory.FullName 'Obsolete Corrosion target directory; absent from Ninja files and CMakeCache.txt'
    }
}

# Only retire a member-local target after Cargo confirms its active workspace.
$workspace = Join-Path $root 'src/rust'
foreach ($member in @(Get-ChildItem -LiteralPath $workspace -Directory)) {
    $manifest = Join-Path $member.FullName 'Cargo.toml'
    $target = Join-Path $member.FullName 'target'
    if (!(Test-Path -LiteralPath $manifest) -or !(Test-Path -LiteralPath $target)) { continue }
    $metadataText = & cargo metadata --manifest-path $manifest --format-version 1 --no-deps --offline --locked
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed: $manifest" }
    $metadata = [string]::Join([Environment]::NewLine, $metadataText) | ConvertFrom-Json
    $workspaceRoot = [IO.Path]::GetFullPath($metadata.workspace_root)
    $active = [IO.Path]::GetFullPath($metadata.target_directory)
    if ($workspaceRoot -ne $workspace -or $active -ne (Join-Path $workspace 'target')) {
        throw "Unexpected Cargo workspace/target directory for $manifest"
    }
    Add-Candidate $target 'Legacy member-local target; Cargo metadata selects src/rust/target'
}

if ($IncludeIncremental) {
    foreach ($relative in @('src/rust/target/debug/incremental', 'starlight/target/debug/incremental', 'src/instrumentation/loopback/target/debug/incremental')) {
        $target = Join-Path $root $relative
        if (Test-Path -LiteralPath $target) {
            Add-Candidate $target 'Regenerable incremental compilation cache; executable and PDB outputs stay in place'
        }
    }
}

$result = [ordered]@{
    schema = 1
    applied = [bool]$Apply
    measuredAt = [DateTimeOffset]::UtcNow.ToString('o')
    logicalBytes = [long](($candidates | Measure-Object bytes -Sum).Sum)
    candidates = @($candidates.ToArray())
    note = 'Logical file bytes. Existing hardlinks and filesystem allocation may change actual space reclaimed. Active outputs, dependencies and their sources are retained.'
}
$reportPath = $null
if ($Report) {
    $reportPath = [IO.Path]::GetFullPath($Report)
    if (!$reportPath.StartsWith((Join-Path $root '.agent-work') + $separator, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Write diagnostic reports below .agent-work/.'
    }
}
if ($Apply) {
    foreach ($candidate in $candidates) {
        $full = Assert-LocalDirectory (Join-Path $root $candidate.path)
        Remove-Item -LiteralPath $full -Recurse -Force
    }
}
$json = $result | ConvertTo-Json -Depth 6
if ($reportPath) {
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($reportPath)) | Out-Null
    [IO.File]::WriteAllText($reportPath, $json + [Environment]::NewLine)
}
$json
