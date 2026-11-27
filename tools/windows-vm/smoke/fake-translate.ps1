# Checklist item 4a: point RPGMrt at the host's fake LLM (tools/windows-vm/
# fake-llm.py, reached at 10.0.2.100:8080) and translate a game from the CLI.
param([Parameter(Mandatory)] [string] $Rpgmrt, [Parameter(Mandatory)] [string] $Game)
$env:RUST_BACKTRACE = '0'
$p = "$env:LOCALAPPDATA\RPGMrt\config.json"
$c = if (Test-Path $p) { Get-Content $p -Raw | ConvertFrom-Json } else { [pscustomobject]@{ config_version = 4 } }
$c | Add-Member -Force connections @(@{ id = 'fake'; name = 'Fake'; address = 'http://10.0.2.100:8080/v1'; model = 'fake-mt' })
$c | Add-Member -Force active_connection 'fake'
# The connection only translates when the translator is 'endpoint'; a Self Host
# selection (selfhost.ps1, `models use`) would otherwise stay the translator.
$c | Add-Member -Force translator 'endpoint'
New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null
# No BOM: Windows PowerShell's -Encoding utf8 adds one and RPGMrt rejects it.
[IO.File]::WriteAllText($p, ($c | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding $false))
$t = Get-Date
& $Rpgmrt translate $Game *>&1 | Select-Object -Last 7 | Out-String -Width 220
"exit=$LASTEXITCODE seconds=$([int]((Get-Date) - $t).TotalSeconds)"
