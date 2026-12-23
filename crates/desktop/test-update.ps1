# Installs the last PlanForge, then this build over it, and checks what is left.
# It changes the computer it runs on, so it is for CI only.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This installs and removes apps. It runs in CI only.' }

function Install($file) {
    $done = Start-Process $file -ArgumentList '/S' -Wait -PassThru
    if ($done.ExitCode) { throw "$file ended with $($done.ExitCode)" }
}
function Check($what, $ok) {
    if (-not $ok) { throw "Failed: $what" }
    "ok: $what"
}

$apps = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$desktop = [Environment]::GetFolderPath('Desktop')

gh release download v0.15.1 --repo nooblk-98/planforge --pattern '*-setup.exe' --dir old
Install (Get-Item old\*-setup.exe).FullName
Check 'PlanForge is installed' (Test-Path "$env:LOCALAPPDATA\PlanForge\planforge-desktop.exe")
New-Item -ItemType Directory -Force "$env:APPDATA\PlanForge" | Out-Null
Set-Content "$env:APPDATA\PlanForge\projects.json" '[]'

Install (Get-Item target\release\bundle\nsis\*-setup.exe).FullName
Check 'XForge is installed' (Test-Path "$env:LOCALAPPDATA\XForge\XForge.exe")
Check 'XForge is in the list of apps' (Test-Path "$apps\XForge")
Check 'XForge is in the Start menu' (Test-Path "$menu\XForge.lnk")
Check 'XForge is on the desktop' (Test-Path "$desktop\XForge.lnk")
Check 'PlanForge is gone' (-not (Test-Path "$env:LOCALAPPDATA\PlanForge"))
Check 'PlanForge is not in the list of apps' (-not (Test-Path "$apps\PlanForge"))
Check 'PlanForge has no shortcuts' (-not (Test-Path "$menu\PlanForge.lnk", "$desktop\PlanForge.lnk" | Where-Object { $_ }))
Check 'Chats and settings are kept' (Test-Path "$env:APPDATA\PlanForge\projects.json")
