[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$SteamExecutable,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [Parameter(Mandatory = $true)][string]$Label,
    [Parameter(Mandatory = $true)][string]$Revision,
    [ValidateSet('warm', 'cold', 'uncontrolled')][string]$CacheState = 'uncontrolled',
    [ValidateRange(5, 300)][int]$TimeoutSeconds = 60,
    [ValidateRange(50, 2000)][int]$PollMilliseconds = 100,
    [switch]$Warmup,
    [string[]]$SteamArguments = @()
)

$ErrorActionPreference = 'Stop'
if (Get-Process -Name steam, steamwebhelper -ErrorAction SilentlyContinue) {
    throw 'Steam or steamwebhelper is running. Close Steam before capturing; this script never terminates an existing client.'
}
$executable = (Resolve-Path -LiteralPath $SteamExecutable).Path
$steamDirectory = [IO.Path]::GetDirectoryName($executable)
$output = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Path $output -Force | Out-Null
$captureId = (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '-' + [Guid]::NewGuid().ToString('N').Substring(0, 8)
$tracePath = Join-Path $output ($captureId + '.jsonl')
$metadataPath = Join-Path $output ($captureId + '.metadata.json')
$configPath = Join-Path $steamDirectory 'millennium/config/config.json'
$dllPath = Join-Path $steamDirectory 'millennium/lib/millennium.dll'
$manifestPath = Join-Path $steamDirectory 'package/steam_client_win64.manifest'
$configuration = if (Test-Path -LiteralPath $configPath) { Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json } else { $null }

function File-Hash([string]$Path) {
    if (Test-Path -LiteralPath $Path -PathType Leaf) { return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
    return $null
}

$metadata = [ordered]@{
    schema = 1
    label = $Label
    revision = $Revision
    cache_state = $CacheState
    cache_note = 'Operator-supplied cache label; this script neither flushes nor verifies OS disk caches.'
    warmup = [bool]$Warmup
    trace_file = [IO.Path]::GetFileName($tracePath)
    captured_at_utc = [DateTimeOffset]::UtcNow.ToString('o')
    process_start_epoch_ms = $null
    poll_interval_ms = $PollMilliseconds
    configuration_sha256_before = File-Hash $configPath
    installed_dll_sha256 = File-Hash $dllPath
    steam_manifest_sha256 = File-Hash $manifestPath
    steam_build = if (Test-Path -LiteralPath $manifestPath) {
        $manifest = Get-Content -LiteralPath $manifestPath -Raw
        if ($manifest -match '(?m)"version"\s+"(\d+)"') { $Matches[1] } else { $null }
    } else { $null }
    steam_exe_version = (Get-Item -LiteralPath $executable).VersionInfo.FileVersion
    plugin_directories = @(Get-ChildItem -LiteralPath (Join-Path $steamDirectory 'millennium/plugins') -Directory -ErrorAction SilentlyContinue).Count
    theme_directories = @(Get-ChildItem -LiteralPath (Join-Path $steamDirectory 'millennium/themes') -Directory -ErrorAction SilentlyContinue).Count
    enabled_plugins = @($configuration.plugins.enabledPlugins)
    active_theme = $configuration.themes.activeTheme
    machine = @{ logical_processors = [Environment]::ProcessorCount; os = [Environment]::OSVersion.VersionString; architecture = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString() }
    arguments = $SteamArguments
    status = 'launching'
    observed_peak_working_set_bytes = 0L
    observed_peak_private_bytes = 0L
    observed_cpu_seconds = 0.0
    resource_note = 'Polling sums current steam/steamwebhelper processes. Peaks are sampled lower bounds, and CPU excludes exited helpers. Diagnostic tracing and polling add overhead.'
}

try {
    $launch = @{ FilePath = $executable; WorkingDirectory = $steamDirectory; WindowStyle = 'Hidden'; PassThru = $true; Environment = @{ MILLENNIUM_STARTUP_TRACE = $tracePath } }
    if ($SteamArguments.Count) { $launch.ArgumentList = $SteamArguments }
    $process = Start-Process @launch
    $metadata.process_id = $process.Id
    $metadata.process_start_epoch_ms = ([DateTimeOffset]$process.StartTime.ToUniversalTime()).ToUnixTimeMilliseconds()
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $observedGate = $false
    $settledAt = $null
    while ($timer.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        $workingSet = 0L
        $privateBytes = 0L
        $cpuSeconds = 0.0
        foreach ($sample in @(Get-Process -Name steam, steamwebhelper -ErrorAction SilentlyContinue)) {
            try {
                $workingSet += $sample.WorkingSet64
                $privateBytes += $sample.PrivateMemorySize64
                $cpuSeconds += $sample.TotalProcessorTime.TotalSeconds
            } catch { }
        }
        $metadata.observed_peak_working_set_bytes = [Math]::Max($metadata.observed_peak_working_set_bytes, $workingSet)
        $metadata.observed_peak_private_bytes = [Math]::Max($metadata.observed_peak_private_bytes, $privateBytes)
        $metadata.observed_cpu_seconds = [Math]::Max($metadata.observed_cpu_seconds, $cpuSeconds)
        if (Test-Path -LiteralPath $tracePath) {
            $observedBackend = $false
            $observedSdk = $false
            $observedSdkReceived = $false
            $observedTheme = $false
            # Share with the native writer; ReadAllLines denies its existing write handle on Windows.
            $reader = [IO.StreamReader]::new([IO.File]::Open($tracePath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite))
            try { $snapshot = $reader.ReadToEnd() } finally { $reader.Dispose() }
            # A write may be in flight. Invalid/partial lines are retried in the next snapshot.
            foreach ($line in ($snapshot -split "`n")) {
                try {
                    $row = $line | ConvertFrom-Json
                    if ($row.event -eq 'backends_settled') { $observedBackend = $true }
                    if ($row.event -eq 'sdk_ready_received') { $observedSdkReceived = $true }
                    if ($row.event -eq 'frontend' -and $row.data.event -eq 'sdk_ready') { $observedSdk = $true }
                    if ($row.event -eq 'frontend' -and $row.data.event -eq 'theme_injection_finished') { $observedTheme = $true }
                    if ($row.event -eq 'frontend' -and $row.data.event -eq 'gate_released') { $observedGate = $true }
                } catch { }
            }
        }
        if ($observedGate -and $observedBackend -and $observedSdk -and $observedSdkReceived -and $observedTheme) {
            if ($null -eq $settledAt) { $settledAt = $timer.Elapsed.TotalMilliseconds }
            if ($timer.Elapsed.TotalMilliseconds - $settledAt -ge 500) { break }
        }
        Start-Sleep -Milliseconds $PollMilliseconds
    }
    $metadata.capture_elapsed_ms = $timer.Elapsed.TotalMilliseconds
    $metadata.status = if ($null -ne $settledAt -and $timer.Elapsed.TotalMilliseconds - $settledAt -ge 500) { 'gate_observed' } else { 'timeout' }
} catch {
    $metadata.status = 'capture_error'
    $metadata.error = $_.Exception.Message
} finally {
    $metadata.configuration_sha256_after = File-Hash $configPath
    $metadata.configuration_changed = $metadata.configuration_sha256_before -ne $metadata.configuration_sha256_after
    $metadata | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $metadataPath -Encoding utf8NoBOM
}
Write-Output $metadataPath
if ($metadata.status -ne 'gate_observed') { exit 2 }
