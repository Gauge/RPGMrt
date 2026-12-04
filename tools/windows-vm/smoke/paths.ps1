# Smoke checklist item 9: long paths, NTFS name rules and Unicode name
# aliases. Builds three copies of an MV sample under C:\games-paths
# and runs `rpgmrt translate` and `rpgmrt launch --check` on each.
# Usage: paths.ps1 -Rpgmrt <rpgmrt.exe> -Game <MV game folder>
param([Parameter(Mandatory)] [string] $Rpgmrt, [Parameter(Mandatory)] [string] $Game,
      [string] $Only = '')   # 'long' runs only the long-path case; '' runs all
$ErrorActionPreference = 'Continue'
$env:RUST_BACKTRACE = '0'
$root = 'C:\games-paths'
Remove-Item -Recurse -Force "\\?\$root" -EA 0
Get-ChildItem "$env:LOCALAPPDATA\RPGMrt\games" -Directory -EA 0 | Where-Object Name -match '^(Game Copy|unicode|ntfs)\.' | Remove-Item -Recurse -Force
New-Item -ItemType Directory -Force $root | Out-Null
"LongPathsEnabled=" + (Get-ItemPropertyValue HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem LongPathsEnabled)

function Run([string] $label, [string] $dir) {
    "=== $label ($($dir.Length) chars)"
    $out = & $Rpgmrt translate $dir *>&1 | Out-String -Width 220
    ($out -split "`n" | Select-String -Pattern 'trailing|case|differ|name|alias|Unicode|Working copy|exit|Error' | Select-Object -First 12) -join "`n"
    "translate exit=$LASTEXITCODE"
    & $Rpgmrt launch --check --seconds 5 $dir *>&1 | Select-Object -Last 4 | Out-String -Width 220
    "launch --check exit=$LASTEXITCODE"
}

if ($Only -and $Only -ne 'long') { } else {
# 1. Long path: the game folder alone is past MAX_PATH (260).
$seg = 'a-rather-long-folder-name-to-push-past-max-path-x'
$long = "$root\long\$seg\$seg\$seg\$seg\Game Copy"
robocopy $Game $long /E /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
Run 'long path' $long
if ($Only -eq 'long') { return }
}

# 2. Unicode aliases: the data asks for an NFD name, the file is NFC.
$uni = "$root\unicode"
robocopy $Game $uni /E /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
$sys = "$uni\www\data\System.json"
$json = [IO.File]::ReadAllText($sys)
$title = ([regex]'"title1Name":"([^"]*)"').Match($json).Groups[1].Value
$nfc = [string][char]0x3058             # じ (NFC)
$nfd = [string][char]0x3057 + [char]0x3099  # し + combining dakuten (NFD)
$file = Get-ChildItem "$uni\www\img\titles1" | Where-Object BaseName -eq $title | Select-Object -First 1
if ($file) {
    Rename-Item $file.FullName ($nfc + $file.Extension)
    [IO.File]::WriteAllText($sys, $json.Replace("""title1Name"":""$title""", """title1Name"":""$nfd"""))
    "title1 '$title' -> file NFC, data NFD"
} else { 'no title1Name in System.json; alias case not set up' }
Run 'unicode alias' $uni
$copy = Get-ChildItem "$env:LOCALAPPDATA\RPGMrt\games" -Directory | Where-Object Name -like 'unicode*' | Select-Object -First 1
if ($copy) {
    $names = (Get-ChildItem "$($copy.FullName)\www\img\titles1").Name | ForEach-Object { ($_.ToCharArray() | ForEach-Object { '{0:X4}' -f [int]$_ }) -join ' ' }
    "working copy titles1 names (code points): " + ($names -join ' | ')
}

# 3. NTFS rules: a trailing-dot name and a case-only twin in one folder.
$ntfs = "$root\ntfs"
robocopy $Game $ntfs /E /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
$pic = "$ntfs\www\img\pictures"
New-Item -ItemType Directory -Force $pic | Out-Null
[IO.File]::WriteAllBytes("\\?\$pic\Trailing.png.", [byte[]](1, 2, 3))
$twins = "$ntfs\www\img\case-twins"
New-Item -ItemType Directory -Force $twins | Out-Null   # must be empty to flip
$cs = fsutil.exe file setCaseSensitiveInfo $twins enable 2>&1
"case sensitivity: $cs"
[IO.File]::WriteAllBytes("$twins\Twin.png", [byte[]](1))
[IO.File]::WriteAllBytes("$twins\twin.png", [byte[]](2))
"case-twins: " + ((Get-ChildItem -LiteralPath $twins -Force).Name -join ', ')
Run 'NTFS names' $ntfs
