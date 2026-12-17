@echo off
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run-app-windows.ps1" %*
exit /b %ERRORLEVEL%
