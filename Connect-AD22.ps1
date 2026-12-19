# Run from a regular Windows PowerShell session with a saved AD22 project active.
$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'Setup.ps1')
$node=Join-Path $PSScriptRoot 'runtime\node.exe'
if (!(Test-Path -LiteralPath $node)) { $node=(Get-Command node.exe).Source }
if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'TraceWake.exe') -PathType Leaf)) { throw 'Missing TraceWake.exe. Extract the complete package.' }
$instances = @(Get-Process -Name X2 -ErrorAction SilentlyContinue | Where-Object {
    $_.MainWindowTitle -like '*Altium Designer (22.*' -or $_.Path -like '*\Altium\AD22\X2.EXE'
})
if ($instances.Count -ne 1) { throw 'Open one AD22 instance and focus the design project first.' }
$project = Join-Path $PSScriptRoot 'bridge\Trace.PrjScr'
$inbox = Join-Path $PSScriptRoot 'bridge\ipc'
$marker = Join-Path $inbox 'started.txt'
$source = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'bridge\TracePanel.pas') -Raw
if (-not $source.Contains("Inbox = '$inbox\';")) { throw 'Update Inbox in TracePanel.pas for this folder first.' }
New-Item -ItemType Directory -Path $inbox -Force | Out-Null
Push-Location -LiteralPath $PSScriptRoot
try {
    # A reply, even one reporting no active project, means the panel is already present.
    $probe = @'
import {Bridge} from './src/bridge.js'
try {
  await new Bridge({timeout:4500}).request('SNAPSHOT')
  console.log('Trace is connected.')
} catch(e) {
  if(e.message.startsWith('AD22 '))process.exitCode=22
  else { console.error(e.message); process.exitCode=1 }
}
'@
    $probe | & $node --input-type=module
    if ($LASTEXITCODE -eq 0) { return }
    if ($LASTEXITCODE -ne 22) { throw 'Check the existing Trace panel and active project.' }
    $before = if (Test-Path -LiteralPath $marker) { (Get-Item -LiteralPath $marker).LastWriteTimeUtc }
    $command = '-RScriptingSystem:RunScript(ProjectName="' + $project + '"|ProcName="StartTrace")'
    Start-Process -FilePath $instances[0].Path -ArgumentList $command -WindowStyle Hidden
    for ($i=0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Test-Path -LiteralPath $marker) -and (Get-Item -LiteralPath $marker).LastWriteTimeUtc -ne $before) {
            $probe | & $node --input-type=module
            if ($LASTEXITCODE -eq 0) { return }
            break
        }
    }
    throw 'Check AD22 for a modal dialog and focus the design project.'
} finally {
    Pop-Location
}
