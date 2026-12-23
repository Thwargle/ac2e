[CmdletBinding()]
param(
    [string]$EngineRoot = 'C:/Program Files/Epic Games/UE_5.9',
    [string]$ToolchainRoot = $env:LINUX_MULTIARCH_ROOT,
    [string]$Python = 'python',
    [string]$Distribution = 'Ubuntu',
    [switch]$UseArchivedGame,
    [switch]$UseBuiltBridges
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$project = Join-Path $root 'Unreal/AC2Unreal.uproject'
$version = (Select-String -Path "$root/Unreal/Config/DefaultGame.ini" -Pattern '^ProjectVersion=(\d+\.\d+\.\d+)$').Matches.Groups[1].Value
$out = "$root/Saved/PublicRelease/$version"
$bridges = (New-Item -Force -ItemType Directory -Path "$out/linux-bridges").FullName
function Run([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with $LASTEXITCODE" }
}
if (!$UseBuiltBridges) {
    & (Join-Path $root 'Build-AC2Network.ps1') -PrepareOnly
    & (Join-Path $root 'Build-AC2Audio.ps1') -PrepareOnly
    $path = (& wsl.exe -d $Distribution -- wslpath -a ($root.Replace('\','/'))).Trim()
    if ($LASTEXITCODE -ne 0 -or !$path) { throw 'Cannot resolve the checkout in WSL.' }
    $mounts = @()
    foreach ($source in 'Network','Audio','References/AC2_Rusted','Release','AC2E/emulator/content/professions-v1.json','AC2E/emulator/content/order-caches-v1.json','AC2E/emulator/content/kill-equipment-7230.json') {
        $mounts += @('-v', ('{0}/{1}:/src/{1}:ro' -f $path,$source))
    }
    Run 'wsl.exe' (@('-d',$Distribution,'--','docker','run','--rm') + $mounts + @(
        '-v',"$path/Saved/PublicRelease/$version/linux-bridges:/out",
        '-v','ac2-linux-cargo-registry:/usr/local/cargo/registry','-v','ac2-linux-cargo-target:/target',
        '-e','CARGO_TARGET_DIR=/target','rust:1.95-bookworm','sh','/src/Release/Build-LinuxBridges.sh'))
}
if (!$UseArchivedGame) {
    $sdk = Get-Content "$EngineRoot/Engine/Config/Linux/Linux_SDK.json" -Raw | ConvertFrom-Json
    if (!$ToolchainRoot) { $ToolchainRoot = "C:/UnrealToolchains/$($sdk.MainVersion)" }
    if ((Get-Content "$ToolchainRoot/ToolchainVersion.txt" -Raw).Trim() -ne $sdk.MainVersion) { throw 'Linux toolchain version mismatch.' }
    $env:LINUX_MULTIARCH_ROOT = $ToolchainRoot
    $env:TMP = (New-Item -Force -ItemType Directory -Path "$out/linux-cook-temp").FullName
    Run "$EngineRoot/Engine/Build/BatchFiles/Build.bat" @('AC2UnrealEditor','Win64','Development',"-Project=$project",'-WaitMutex','-NoHotReloadFromIDE')
    Run "$EngineRoot/Engine/Build/BatchFiles/Build.bat" @('AC2Unreal','Linux','Shipping',"-Project=$project",'-WaitMutex','-NoHotReloadFromIDE')
    Run "$EngineRoot/Engine/Binaries/Win64/UnrealEditor-Cmd.exe" @($project,'-run=AC2Inspect','-MaterialsOnly','-unattended','-nop4','-NullRHI')
    Run "$EngineRoot/Engine/Build/BatchFiles/RunUAT.bat" @('-WaitForUATMutex','BuildCookRun','-ubtargs=-WaitMutex',"-project=$project",'-noP4','-platform=Linux','-architecture=x64','-clientconfig=Shipping','-skipbuildeditor','-skipbuildclient','-cook','-stage','-pak','-archive',"-archivedirectory=$out/linux-game",'-unattended','-utf8output')
}
Run 'wsl.exe' @('-d',$Distribution,'--','python3',(& wsl.exe -d $Distribution -- wslpath -a "$($PSScriptRoot.Replace('\','/'))/Test-LinuxUpdate.py").Trim())
Run $Python @("$PSScriptRoot/package_linux.py",$out,$version)
if (Test-Path "$out/AC2-Unreal-Setup-$version.exe") { Run $Python @("$PSScriptRoot/release_site.py",$out,$version) }
