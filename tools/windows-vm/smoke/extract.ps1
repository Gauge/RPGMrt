# Checklist item 1: give the ZIP the web mark a browser adds, extract it with
# Explorer's ZIP handler on tester's desktop (it carries the mark to every
# file), then scan the folder with Defender and report what it found.
param([Parameter(Mandatory)] [string] $Zip)
$dest = Split-Path -Parent $Zip
$dir = Join-Path $dest ([IO.Path]::GetFileNameWithoutExtension($Zip))
Set-Content -Path $Zip -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3`r`nHostUrl=https://example.invalid/$(Split-Path -Leaf $Zip)"
$job = 'C:\rpgmrt-tools\extract-job.ps1'
Set-Content $job -Value @"
`$s = New-Object -ComObject Shell.Application
`$s.Namespace('$dest').CopyHere(`$s.Namespace('$Zip').Items(), 16)
'done' | Out-File C:\rpgmrt-tools\extract.done
"@
Remove-Item C:\rpgmrt-tools\extract.done -EA 0
& C:\rpgmrt-tools\gui-run.ps1 -Exe powershell.exe -Arguments "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File $job" | Out-Null
for ($i = 0; $i -lt 60 -and -not (Test-Path C:\rpgmrt-tools\extract.done); $i++) { Start-Sleep 1 }
"extracted: " + ((Get-ChildItem $dir).Name -join ', ')
"web mark on rpgmrt.exe: " + ((Get-Content "$dir\rpgmrt.exe" -Stream Zone.Identifier -EA 0) -join ' ')
$before = @(Get-MpThreatDetection).Count
Start-MpScan -ScanType CustomScan -ScanPath $dir
"Defender: signatures $((Get-MpComputerStatus).AntivirusSignatureLastUpdated), new detections $(@(Get-MpThreatDetection).Count - $before)"
# A launch through ShellExecute (what a double-click does) for the SmartScreen check.
Set-Content C:\rpgmrt-tools\launch.ps1 -Value "Start-Process '$dir\rpgmrt.exe' -WorkingDirectory '$dir'"
