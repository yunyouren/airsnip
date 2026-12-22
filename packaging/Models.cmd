@echo off
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0models.ps1"
pause
