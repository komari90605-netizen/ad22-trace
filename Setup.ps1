$ErrorActionPreference='Stop'
$node=Join-Path $PSScriptRoot 'runtime\node.exe'
if (!(Test-Path -LiteralPath $node)) { $node=(Get-Command node.exe -ErrorAction Stop).Source }
& $node (Join-Path $PSScriptRoot 'src\setup.js')
if ($LASTEXITCODE -ne 0) { throw 'Setup failed. Extract the complete ZIP or run npm ci --ignore-scripts for a source checkout.' }
