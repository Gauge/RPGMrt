# Smoke item 3b: data folder move across volumes. %APPDATA% is redirected to
# D:\Roaming (a second virtual disk); the move must copy, verify byte for
# byte and remove the old folder, and survive a kill during the copy.
param([Parameter(Mandatory)] [string] $Rpgmrt, [ValidateSet('full','kill')] [string] $Mode = 'full', [int] $KillAfterMs = 2500)
$env:RUST_BACKTRACE = '0'
$local = "$env:LOCALAPPDATA\RPGMrt"; $roam = 'D:\Roaming\RPGMrt'
function Manifest([string] $dir) {
    Get-ChildItem -Recurse -File -Force $dir | Where-Object { $_.Name -notin 'RPGMrt-data-moved.txt' -and $_.Name -notlike '*.lock' -and $_.FullName -notlike '*\activity\*' } |
        ForEach-Object { "$($_.FullName.Substring($dir.Length)) $((Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash)" } | Sort-Object
}
if (-not (Test-Path $local)) { throw "no $local; the data is elsewhere" }
Remove-Item -Recurse -Force $roam -EA 0
New-Item -ItemType Directory -Force D:\Roaming | Out-Null
robocopy $local $roam /E /COPY:DAT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
$before = Manifest $roam
$size = (Get-ChildItem -Recurse -File -Force $roam | Measure-Object Length -Sum).Sum
"old folder on D: $([math]::Round($size/1MB)) MB in $($before.Count) files"
Remove-Item -Recurse -Force $local
Start-Sleep 15
$env:APPDATA = 'D:\Roaming'
if ($Mode -eq 'full') {
    $t = Get-Date
    $out = & $Rpgmrt library *>&1 | Out-String -Width 250
    "--- first start ($([int]((Get-Date) - $t).TotalSeconds) s):"
    ($out -split "`r?`n" | Where-Object { $_ -and $_ -notmatch '^\s*(At |\+|CategoryInfo|FullyQualified)' } | Select-Object -First 12) -join "`n"
} else {
    $p = Start-Process $Rpgmrt -ArgumentList 'library' -PassThru -NoNewWindow -RedirectStandardOutput C:\rpgmrt-tools\xvol.out -RedirectStandardError C:\rpgmrt-tools\xvol.err
    Start-Sleep -Milliseconds $KillAfterMs
    Get-CimInstance Win32_Process | Where-Object Name -like 'rpgmrt*' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -EA 0 }
    "--- killed after $KillAfterMs ms; progress so far:"
    (Get-Content C:\rpgmrt-tools\xvol.err, C:\rpgmrt-tools\xvol.out -EA 0 | Select-Object -Last 4) -join "`n"
    "after kill: local=$(Test-Path $local); staging=$((Get-ChildItem -Force $env:LOCALAPPDATA -Filter '*RPGMrt*' | ForEach-Object Name) -join ', '); old intact=$(((Compare-Object $before (Manifest $roam)) | Measure-Object).Count -eq 0)"
    $out = & $Rpgmrt library *>&1 | Out-String -Width 250
    '--- restart:'
    ($out -split "`r?`n" | Where-Object { $_ -and $_ -notmatch '^\s*(At |\+|CategoryInfo|FullyQualified)' } | Select-Object -First 6) -join "`n"
}
$after = Manifest $local
"local: $(Test-Path $local); old folder now: $((Get-ChildItem -Force $roam -EA 0).Name -join ', ')"
$missing = @($before | Where-Object { $_ -notin $after })
"every old file present with the same SHA-256: $($missing.Count -eq 0) ($($before.Count) files checked, activity logs excluded; $($missing.Count) missing or different)"
$missing | Select-Object -First 5
"leftover staging: $((Get-ChildItem -Force $env:LOCALAPPDATA -Filter '*RPGMrt*' | Where-Object Name -ne 'RPGMrt' | ForEach-Object Name) -join ', ')"
