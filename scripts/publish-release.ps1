param([string]$GhPath='gh',[switch]$Prerelease)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
Set-Location $root
if ((git status --porcelain).Count -ne 0) {throw 'Commit and push the source before publishing.'}
$sha=(git rev-parse HEAD).Trim()
$remote=(git remote get-url origin).Trim()
if($remote -notin @('https://github.com/usernotfound444/NetSense.git','https://github.com/usernotfound444/NetSense')) {throw 'Unexpected origin.'}
$remoteHead=((git ls-remote origin refs/heads/main) -split '\s+')[0]
if($remoteHead -ne $sha) {throw 'Local HEAD is not the published main commit.'}
$installer=Join-Path $root 'src-tauri\target\release\bundle\nsis\NetSense_1.0.0_x64-setup.exe'
if(!(Test-Path -LiteralPath $installer)) {throw 'Build the Windows installer first.'}
$out=Join-Path $root 'release-assets'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$copy=Join-Path $out 'NetSense_1.0.0_x64-setup.exe'
Copy-Item -LiteralPath $installer -Destination $copy -Force
$hash=(Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash.ToLowerInvariant()
$notes=Join-Path $out 'RELEASE_NOTES.md'
Copy-Item -LiteralPath (Join-Path $root 'RELEASE_NOTES.md') -Destination $notes -Force
$notesHash=(Get-FileHash -LiteralPath $notes -Algorithm SHA256).Hash.ToLowerInvariant()
$sums=Join-Path $out 'SHA256SUMS.txt'
[IO.File]::WriteAllText($sums,"$hash  NetSense_1.0.0_x64-setup.exe"+[char]10+"$notesHash  RELEASE_NOTES.md"+[char]10,[Text.UTF8Encoding]::new($false))
$oldToken=$env:GH_TOKEN
try {
    $credential="protocol=https
host=github.com

" | git credential fill
    $line=$credential | Where-Object {$_ -like 'password=*'} | Select-Object -First 1
    if(!$line) {throw 'GitHub credential unavailable.'}
    $env:GH_TOKEN=$line.Substring(9)
    $account=(& $GhPath api user --jq .login).Trim()
    if($LASTEXITCODE -ne 0 -or $account -ne 'usernotfound444') {throw 'Unexpected GitHub account.'}
    $repo=& $GhPath repo view usernotfound444/NetSense --json visibility,defaultBranchRef | ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $repo.visibility -ne 'PRIVATE' -or $repo.defaultBranchRef.name -ne 'main') {throw 'Repository visibility or branch differs.'}
    & $GhPath release view v1.0.0 --repo usernotfound444/NetSense *> $null
    if($LASTEXITCODE -eq 0) {throw 'Release already exists. No assets were overwritten.'}
    $tag=(git ls-remote --tags origin refs/tags/v1.0.0 'refs/tags/v1.0.0^{}')
    if($tag) {throw 'Remote tag already exists. Inspect it before publishing.'}
    $releaseArgs=@('release','create','v1.0.0',$copy,$sums,$notes,'--repo','usernotfound444/NetSense','--target',$sha,'--title','NetSense 1.0.0','--notes-file','RELEASE_NOTES.md')
    if($Prerelease) {$releaseArgs+='--prerelease'}
    & $GhPath @releaseArgs
    if($LASTEXITCODE -ne 0) {throw 'Release creation failed.'}
    $verify=Join-Path $root ('.qa-results\release-verify-'+[guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $verify | Out-Null
    & $GhPath release download v1.0.0 --repo usernotfound444/NetSense --dir $verify
    if($LASTEXITCODE -ne 0) {throw 'Release asset download failed.'}
    $remoteHash=(Get-FileHash -LiteralPath (Join-Path $verify 'NetSense_1.0.0_x64-setup.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
    $remoteSums=(Get-FileHash -LiteralPath (Join-Path $verify 'SHA256SUMS.txt') -Algorithm SHA256).Hash
    $remoteNotes=(Get-FileHash -LiteralPath (Join-Path $verify 'RELEASE_NOTES.md') -Algorithm SHA256).Hash.ToLowerInvariant()
    if($remoteHash -ne $hash -or $remoteNotes -ne $notesHash -or $remoteSums -ne (Get-FileHash -LiteralPath $sums -Algorithm SHA256).Hash) {throw 'Uploaded checksums do not match.'}
    & $GhPath release view v1.0.0 --repo usernotfound444/NetSense --json url,tagName,isPrerelease,assets
} finally {$env:GH_TOKEN=$oldToken}
