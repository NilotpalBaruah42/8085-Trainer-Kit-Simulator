# List the running trainer8085.exe process and the WebView2 processes that it owns.
# WebView2 children are found by the app identifier in their command line
# (the WebView2 user data folder: %LOCALAPPDATA%\com.nilotpalbaruah.trainer8085).
$main = Get-Process trainer8085 -ErrorAction SilentlyContinue
if (-not $main) {
    Write-Output "NOT_RUNNING"
    exit 1
}
$total = 0.0
foreach ($p in @($main)) {
    $mb = [math]::Round($p.WorkingSet64 / 1MB, 1)
    $total += $mb
    Write-Output ("MAIN pid={0} ws={1}MB private={2}MB" -f $p.Id, $mb, [math]::Round($p.PrivateMemorySize64 / 1MB, 1))
}
$web = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like '*com.nilotpalbaruah.trainer8085*' }
foreach ($c in $web) {
    $p = Get-Process -Id $c.ProcessId -ErrorAction SilentlyContinue
    if ($p) {
        $mb = [math]::Round($p.WorkingSet64 / 1MB, 1)
        $total += $mb
        Write-Output ("WEBVIEW2 pid={0} parent={1} ws={2}MB private={3}MB" -f $p.Id, $c.ParentProcessId, $mb, [math]::Round($p.PrivateMemorySize64 / 1MB, 1))
    }
}
Write-Output ("WEBVIEW2_COUNT={0}" -f @($web).Count)
Write-Output ("TOTAL_WS_MB={0}" -f [math]::Round($total, 1))
