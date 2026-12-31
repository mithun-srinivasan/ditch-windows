# Packs up and restores a real Windows machine, then checks the result.
# This CHANGES the machine it runs on, so it only runs on CI.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $env:CI) { throw 'This script changes the PC it runs on. It is for CI only.' }

# Stops the script unless the condition is true.
function Check($condition, $what) {
    if (-not $condition) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}
# Runs the program and keeps its exit code in $code.
function Ditch { & $Exe @args; $script:code = $LASTEXITCODE }

$personalize = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$accent = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent'
$userFonts = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'
$docs = [Environment]::GetFolderPath('MyDocuments')
$env:RESTIC_PASSWORD = 'ci only'
$repo = Join-Path $env:RUNNER_TEMP 'my repo'

# --- The "old PC"
New-Item -ItemType Directory -Force "$docs\work\deep", "$docs\node_modules" | Out-Null
Set-Content "$docs\report.txt" 'original'
Set-Content "$docs\work\deep\naïve ☃.txt" 'unicode'
Set-Content "$docs\node_modules\junk.txt" 'junk'
foreach ($k in $personalize, $accent) { if (-not (Test-Path $k)) { New-Item -Force $k | Out-Null } }
Set-ItemProperty $personalize AppsUseLightTheme 0 -Type DWord
Set-ItemProperty $accent AccentColorMenu 0x00337711 -Type DWord
Add-Type -AssemblyName System.Drawing
$wall = Join-Path $env:RUNNER_TEMP 'wall.bmp'
$bmp = [Drawing.Bitmap]::new(8, 8); $bmp.Save($wall, [Drawing.Imaging.ImageFormat]::Bmp); $bmp.Dispose()
Set-ItemProperty 'HKCU:\Control Panel\Desktop' WallPaper $wall
$fontFile = Join-Path $env:RUNNER_TEMP 'CiTestFont.ttf'
Copy-Item "$env:SystemRoot\Fonts\arial.ttf" $fontFile
if (-not (Test-Path $userFonts)) { New-Item -Force $userFonts | Out-Null }
Set-ItemProperty $userFonts 'CI Test Font (TrueType)' $fontFile

Ditch setup --repo $repo
Check ($code -eq 0) 'setup downloads restic and writes a config'
$modules = 'files,fonts,theme,default-apps,wifi'
if (Get-Command winget -ErrorAction SilentlyContinue) { $modules += ',winget' } else { Write-Host 'winget is not on this image; skipping apps' }
Ditch backup --only $modules
Check ($code -in 0, 3) "backup finishes (exit code $code)"

# --- The "new PC"
Set-Content "$docs\report.txt" 'edited later'
Remove-Item -Recurse "$docs\work", "$docs\node_modules"
Set-ItemProperty $personalize AppsUseLightTheme 1 -Type DWord
Set-ItemProperty $accent AccentColorMenu 1 -Type DWord
Remove-ItemProperty $userFonts 'CI Test Font (TrueType)'
Remove-Item $fontFile, $wall

Ditch restore
Check ($code -eq 0) 'preview works'
Check ((Get-Content "$docs\report.txt") -eq 'edited later') 'preview changes nothing'
# Quoted: the function above would split a bare list into separate arguments.
Ditch restore --apply --yes --only 'files,fonts,theme,default-apps'
Check ($code -eq 0) "restore succeeds (exit code $code)"
Check ((Get-Content "$docs\report.txt") -eq 'original') 'file restored'
Check ((Get-Content "$docs\report.txt.bak") -eq 'edited later') 'edited file kept as .bak'
Check ((Get-Content "$docs\work\deep\naïve ☃.txt") -eq 'unicode') 'nested unicode file restored'
Check (-not (Test-Path "$docs\node_modules")) 'excluded folder left out'
Check ((Get-ItemProperty $personalize).AppsUseLightTheme -eq 0) 'dark mode restored'
Check ((Get-ItemProperty $accent).AccentColorMenu -eq 0x00337711) 'accent color restored'
$newWall = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
Check ($newWall -like '*restored*wallpaper.bmp' -and (Test-Path $newWall)) 'wallpaper restored'
$font = (Get-ItemProperty $userFonts).'CI Test Font (TrueType)'
Check ($font -and (Test-Path $font)) 'font restored and registered'
Check (Test-Path "$env:APPDATA\ditch-windows\restored\default-apps.md") 'default apps checklist written'
Ditch verify --read-data
Check ($code -eq 0) 'verify passes'
Check (-not (Get-ChildItem "$env:APPDATA\ditch-windows\tmp")) 'no temporary files left'
$env:RESTIC_PASSWORD = 'wrong'
Ditch list
Check ($code -eq 1) 'wrong passphrase is refused'
# The refusal above leaves exit code 1 behind, which would fail the CI step.
exit 0
