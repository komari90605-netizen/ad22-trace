@echo off
cd /d "%~dp0"
if exist "runtime\node.exe" (
  "runtime\node.exe" src\setup.js
) else (
  node.exe src\setup.js
)
if errorlevel 1 pause
