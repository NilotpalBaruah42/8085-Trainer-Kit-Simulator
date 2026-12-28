# Measure startup time and idle memory of the built desktop application.
# Usage: powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/measure_app.ps1
param(
    [string]$Exe = (Join-Path $PSScriptRoot "..\src-tauri\target\release\trainer8085.exe"),
    [int]$IdleSeconds = 5
)

$Exe = (Resolve-Path $Exe).Path

function Get-Descendants([int]$ParentId) {
    $all = Get-CimInstance Win32_Process
    $result = @()
    $queue = New-Object System.Collections.Queue
    $queue.Enqueue($ParentId)
    while ($queue.Count -gt 0) {
        $current = $queue.Dequeue()
        foreach ($proc in $all) {
            if ($proc.ParentProcessId -eq $current) {
                $result += $proc
                $queue.Enqueue([int]$proc.ProcessId)
            }
        }
    }
    return $result
}

$sw = [System.Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $Exe -PassThru
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 25
    $process.Refresh()
    if ($process.HasExited) { break }
    if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -ne "") { break }
}
$sw.Stop()
$startupMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 0)

if ($process.HasExited) {
    Write-Output "PROCESS_EXITED code=$($process.ExitCode)"
    exit 1
}

Start-Sleep -Seconds $IdleSeconds
$process.Refresh()
$mainMb = [math]::Round($process.WorkingSet64 / 1MB, 1)
$children = Get-Descendants $process.Id
$childMb = 0.0
foreach ($child in $children) {
    try {
        $p = Get-Process -Id $child.ProcessId -ErrorAction Stop
        $childMb += $p.WorkingSet64 / 1MB
    } catch { }
}
Write-Output "TITLE=$($process.MainWindowTitle)"
Write-Output "WINDOW_HANDLE=$($process.MainWindowHandle)"
Write-Output "STARTUP_MS=$startupMs"
Write-Output "IDLE_MAIN_MB=$mainMb"
Write-Output "IDLE_CHILD_PROCESSES=$($children.Count)"
Write-Output "IDLE_CHILD_MB=$([math]::Round($childMb, 1))"
Write-Output "IDLE_TOTAL_MB=$([math]::Round($mainMb + $childMb, 1))"
Write-Output "EXE_BYTES=$((Get-Item $Exe).Length)"

$closed = $process.CloseMainWindow()
Start-Sleep -Milliseconds 800
if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
foreach ($child in $children) {
    Stop-Process -Id $child.ProcessId -Force -ErrorAction SilentlyContinue
}
Write-Output "CLOSED=$closed"
