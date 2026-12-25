@echo off
rem Starts the trip planner. The first time, it also sets it up in a folder called .venv.
setlocal
cd /d "%~dp0"
title Trip planner
set "OWN=.venv\Scripts\python.exe"
if exist "%OWN%" goto packages

set "PY="
set "CHECK=import sys; sys.exit(sys.version_info < (3, 11))"
py -3 -c "%CHECK%" >nul 2>nul && set "PY=py -3"
if not defined PY python -c "%CHECK%" >nul 2>nul && set "PY=python"
if not defined PY (
  echo Python 3.11 or newer was not found.
  echo Get it from https://www.python.org/downloads/ and tick "Add python.exe to PATH".
  echo Then double-click start.bat again.
  goto stop
)
echo Setting up for the first time. This takes a minute or two and needs internet.
%PY% -m venv .venv || goto failed

:packages
"%OWN%" -c "import requests, numpy, PIL" >nul 2>nul && goto run
"%OWN%" -m pip install --quiet --disable-pip-version-check -r requirements.txt || goto failed

:run
"%OWN%" planner\server.py --open %*
if not errorlevel 1 exit /b 0
goto stop

:failed
echo.
echo The setup did not finish. Check your internet, delete the .venv folder and try again.

:stop
echo.
pause
exit /b 1
