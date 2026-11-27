# First-logon setup for the RPGMrt Windows 11 test VM. Runs once from the
# RPGMRTCFG disc (autounattend.xml FirstLogonCommands), logs to
# C:\rpgmrt-setup.log and powers the VM off; `create` then takes the
# 'clean' snapshot. Defender and SmartScreen stay at their defaults: the
# smoke checklist records how they treat a fresh RPGMrt download.
$ErrorActionPreference = 'Continue'
Start-Transcript -Path C:\rpgmrt-setup.log -Append
$cfg = (Get-Volume | Where-Object FileSystemLabel -eq 'RPGMRTCFG').DriveLetter + ':'
$virtio = (Get-PSDrive -PSProvider FileSystem |
    Where-Object { Test-Path ($_.Root + 'NetKVM') } | Select-Object -First 1).Root
"config disc $cfg, virtio disc $virtio"

# Drivers: network (NetKVM) and the balloon/serial helpers.
foreach ($d in 'NetKVM', 'Balloon', 'vioserial') {
    pnputil /add-driver "$virtio$d\w11\amd64\*.inf" /install
}

# OpenSSH server from the bundled MSI (no Windows Update needed).
Start-Process msiexec.exe -Wait -ArgumentList '/i', "$cfg\openssh.msi", '/qn', 'ADDLOCAL=Server,Client'
$sshData = 'C:\ProgramData\ssh'
New-Item -ItemType Directory -Force $sshData | Out-Null
Copy-Item "$cfg\authorized_keys" "$sshData\administrators_authorized_keys" -Force
icacls "$sshData\administrators_authorized_keys" /inheritance:r /grant 'Administrators:F' /grant 'SYSTEM:F'
New-ItemProperty -Path 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -Force `
    -Value 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' | Out-Null
Set-Service sshd -StartupType Automatic
Start-Service sshd
if (-not (Get-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -DisplayName 'OpenSSH Server (sshd)' `
        -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 | Out-Null
}
Get-NetConnectionProfile | Set-NetConnectionProfile -NetworkCategory Private

# Keep the desktop awake and logged in, so GUI tests have an interactive session.
powercfg /change standby-timeout-ac 0
powercfg /change monitor-timeout-ac 0
powercfg /hibernate off
$wl = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
Set-ItemProperty $wl AutoAdminLogon '1'
Set-ItemProperty $wl DefaultUserName 'tester'
# Throwaway password for the disposable, host-only test VM (see lib.sh).
Set-ItemProperty $wl DefaultPassword 'Rpgmrt-test-1'
Remove-ItemProperty $wl AutoLogonCount -ErrorAction SilentlyContinue
New-Item -Force 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Personalization' | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Personalization' NoLockScreen 1 -Type DWord
Set-ItemProperty 'HKCU:\Control Panel\Desktop' ScreenSaveActive '0'

# Minimum telemetry (Enterprise allows Security level 0) and no
# consumer extras. No automatic updates: the network is host-only anyway.
New-Item -Force 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' AllowTelemetry 0 -Type DWord
Set-Service DiagTrack -StartupType Disabled -ErrorAction SilentlyContinue
New-Item -Force 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU' | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU' NoAutoUpdate 1 -Type DWord
New-Item -Force 'HKLM:\SOFTWARE\Policies\Microsoft\Edge' | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Edge' HideFirstRunExperience 1 -Type DWord

# Let the helper scripts copied in over SSH run (they carry no web mark).
Set-ExecutionPolicy RemoteSigned -Scope LocalMachine -Force

# Show file extensions in Explorer (the checklist names exact files).
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' HideFileExt 0 -Type DWord

# Long paths stay at the Windows default (off): the checklist tests both.
New-Item -ItemType Directory -Force C:\rpgmrt, C:\rpgmrt-tools | Out-Null
Copy-Item "$cfg\gui-run.ps1" C:\rpgmrt-tools\ -Force
Set-ItemProperty C:\rpgmrt-tools\gui-run.ps1 IsReadOnly $false   # disc files are read-only

# Record what a clean system has, for the VC++ system-check item.
Get-ChildItem C:\Windows\System32\vcruntime140*.dll, C:\Windows\System32\msvcp140*.dll -ErrorAction SilentlyContinue |
    Select-Object Name, Length | Out-File C:\rpgmrt-tools\clean-vcruntime.txt
Get-ComputerInfo -Property OsName, OsVersion, OsBuildNumber, WindowsEditionId |
    Out-File C:\rpgmrt-tools\os.txt

# Activate the evaluation online while the install network is up. Without
# it the 2024 evaluation media report "grace time expired" (0xC004F009)
# right after install; activation starts the 90-day evaluation.
cscript //nologo C:\Windows\System32\slmgr.vbs /ato
cscript //nologo C:\Windows\System32\slmgr.vbs /xpr | Out-File C:\rpgmrt-tools\activation.txt

'setup done' | Out-File C:\rpgmrt-setup-done.txt
Stop-Transcript
Stop-Computer -Force
