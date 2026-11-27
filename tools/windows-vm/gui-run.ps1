# Start a program on tester's interactive desktop (session 1) from an SSH
# session (session 0 has no visible desktop). Usage:
#   gui-run.ps1 -Exe C:\path\rpgmrt.exe [-Arguments '...'] [-WorkDir C:\path]
param(
    [Parameter(Mandatory)] [string] $Exe,
    [string] $Arguments = '',
    [string] $WorkDir = ''
)
$name = 'rpgmrt-gui-run'
$ErrorActionPreference = 'Stop'
if (-not $WorkDir) { $WorkDir = Split-Path -Parent $Exe }
if (-not $WorkDir) { $WorkDir = 'C:\rpgmrt-tools' }
$action = if ($Arguments) {
    New-ScheduledTaskAction -Execute $Exe -Argument $Arguments -WorkingDirectory $WorkDir
} else {
    New-ScheduledTaskAction -Execute $Exe -WorkingDirectory $WorkDir
}
$principal = New-ScheduledTaskPrincipal -UserId 'tester' -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
Register-ScheduledTask -TaskName $name -Action $action -Principal $principal -Settings $settings | Out-Null
Start-ScheduledTask -TaskName $name
"started $Exe on the interactive desktop"
