# Checklist items 4b and 10 (VC++): select the CPU catalogue model from the
# staged files (no internet), test it, check the three VC++ DLLs land beside
# llama-server.exe, then delete one and check both failure reports.
param([Parameter(Mandatory)] [string] $Rpgmrt)
$env:RUST_BACKTRACE = '0'
$d = "$env:LOCALAPPDATA\RPGMrt"
New-Item -ItemType Directory -Force "$d\models", "$d\runtime" | Out-Null
Copy-Item C:\rpgmrt\stage\models\* "$d\models\"
Copy-Item C:\rpgmrt\stage\runtime\* "$d\runtime\"
"System32 VC++ before: " + ((Get-ChildItem C:\Windows\System32\vcruntime140.dll, C:\Windows\System32\msvcp140.dll -EA 0).Name -join ', ')
& $Rpgmrt models download hunyuan-hy-mt2-1-8b *>&1 | Select-Object -Last 1 | Out-String -Width 220
& $Rpgmrt models use hunyuan-hy-mt2-1-8b *>&1 | Select-Object -Last 1 | Out-String -Width 220
& $Rpgmrt models --pair ja:en test hunyuan-hy-mt2-1-8b *>&1 | Select-Object -Last 1 | Out-String -Width 220
"test exit=$LASTEXITCODE"
$dlls = Get-ChildItem -Recurse "$d\runtime" -Include vcruntime140*.dll, msvcp140.dll
"app-local DLLs: " + (($dlls | ForEach-Object { $_.FullName.Substring($d.Length) }) -join ', ')
$one = $dlls | Where-Object Name -eq 'vcruntime140_1.dll' | Select-Object -First 1
Remove-Item $one.FullName
"--- deleted $($one.Name)"
& $Rpgmrt system-check *>&1 | Select-String 'Visual C' | Out-String -Width 220
& $Rpgmrt models --pair ja:en test hunyuan-hy-mt2-1-8b *>&1 | Select-Object -Last 1 | Out-String -Width 220
"test exit=$LASTEXITCODE"
