param([Parameter(Mandatory=$true)][string]$Installer,[string]$PreviousInstaller='',[switch]$AllowWebViewCache)
$ErrorActionPreference='Stop'
$installerPath=(Resolve-Path -LiteralPath $Installer).Path
$root=Split-Path -Parent $PSScriptRoot
$qa=Join-Path $root '.qa-results'
New-Item -ItemType Directory -Force -Path $qa | Out-Null
$destination=Join-Path $qa ('install-'+[guid]::NewGuid().ToString('N'))
$keys=@('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*')
function Get-NetSenseInstallations {
    Get-ItemProperty -Path $keys -ErrorAction SilentlyContinue | Where-Object {$_.DisplayName -eq 'NetSense'}
}
if (Get-NetSenseInstallations) {throw 'An existing NetSense installation was found. QA will leave it untouched.'}
if (Get-Process netsense -ErrorAction SilentlyContinue) {throw 'Close NetSense before installer QA.'}
foreach($path in @("$env:APPDATA\dev.chandan.netsense","$env:LOCALAPPDATA\dev.chandan.netsense")) {
    if(Test-Path -LiteralPath $path) {
        $entries=@(Get-ChildItem -LiteralPath $path -Force)
        if(!$AllowWebViewCache -or $entries.Count -ne 1 -or $entries[0].Name -ne 'EBWebView') {
            throw 'Existing NetSense application data was found. Installer QA will leave it untouched.'
        }
    }
}
if ($destination.Contains(' ')) {throw 'NSIS QA requires a workspace path without spaces.'}
$installed=$false
$result=[ordered]@{install=$false;standalone_launch=$false;reinstall=$false;upgrade='unverified';uninstall=$false}
try {
    $first=if($PreviousInstaller) {(Resolve-Path -LiteralPath $PreviousInstaller).Path} else {$installerPath}
    $p=Start-Process -FilePath $first -ArgumentList @('/S',"/D=$destination") -Wait -PassThru -WindowStyle Hidden
    if($p.ExitCode -ne 0) {throw "Installer returned $($p.ExitCode)."}
    $entry=Get-NetSenseInstallations | Where-Object {$_.InstallLocation -and $_.InstallLocation.Trim('"').TrimEnd('\') -eq $destination.TrimEnd('\')}
    if(!$entry -or !(Test-Path -LiteralPath (Join-Path $destination 'netsense.exe'))) {throw 'Installed executable or matching registry entry is missing.'}
    $installed=$true;$result.install=$true
    $oldPath=$env:PATH
    try {
        $env:PATH="$env:SystemRoot\System32;$env:SystemRoot"
        $app=Start-Process -FilePath (Join-Path $destination 'netsense.exe') -ArgumentList @('--data-dir', (Join-Path $destination 'qa-data')) -PassThru
        try {
            for($i=0;$i -lt 40 -and !$app.HasExited;$i++) {
                $app.Refresh()
                if($app.MainWindowHandle -ne 0) {$result.standalone_launch=$true;break}
                Start-Sleep -Milliseconds 500
            }
        } finally {
            if(!$app.HasExited) {
                [void]$app.CloseMainWindow()
                if(!$app.WaitForExit(10000)) {$app.Kill();$app.WaitForExit()}
            }
        }
    } finally {$env:PATH=$oldPath}
    if(!$result.standalone_launch) {throw 'The installed application did not open a window.'}
    $p=Start-Process -FilePath $installerPath -ArgumentList @('/S',"/D=$destination") -Wait -PassThru -WindowStyle Hidden
    if($p.ExitCode -ne 0) {throw "Upgrade returned $($p.ExitCode)."}
    $reinstalled=Test-Path -LiteralPath (Join-Path $destination 'netsense.exe')
    if($PreviousInstaller) {$result.upgrade=if($reinstalled){'passed'}else{'failed'}}
    else {$result.reinstall=$reinstalled}
} finally {
    if($installed) {
        $entry=Get-NetSenseInstallations | Where-Object {$_.InstallLocation -and $_.InstallLocation.Trim('"').TrimEnd('\') -eq $destination.TrimEnd('\')}
        if(!$entry) {throw 'The QA installation registry entry changed. Uninstall was not attempted.'}
        $uninstaller=Get-ChildItem -LiteralPath $destination -File -Filter '*uninstall*.exe' | Select-Object -First 1
        if(!$uninstaller) {throw 'QA uninstaller was not found.'}
        $p=Start-Process -FilePath $uninstaller.FullName -ArgumentList '/S' -Wait -PassThru -WindowStyle Hidden
        $result.uninstall=($p.ExitCode -eq 0 -and !(Test-Path -LiteralPath (Join-Path $destination 'netsense.exe')) -and !(Get-NetSenseInstallations))
    }
    $result | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $qa 'installer-results.json')
}
$result
if(!$result.install -or (!$result.reinstall -and $result.upgrade -ne 'passed') -or !$result.uninstall) {exit 1}
