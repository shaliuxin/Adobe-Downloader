@echo off
setlocal EnableExtensions
cd /d "%~dp0"

call :find_python
if not defined PYTHON_EXE (
  echo [ERROR] Python 3.8+ was not found.
  echo Install Python from https://www.python.org/downloads/ and check "Add Python to PATH".
  echo.
  pause
  exit /b 1
)

echo Starting Adobe Downloader (Windows) with %PYTHON_EXE%
"%PYTHON_EXE%" adobe_downloader_win.py --gui %*
exit /b %ERRORLEVEL%

:find_python
set "PYTHON_EXE="
py -3 --version >nul 2>&1
if not errorlevel 1 (
  for /f "delims=" %%P in ('py -3 -c "import sys; print(sys.executable)" 2^>nul') do set "PYTHON_EXE=%%P"
  if defined PYTHON_EXE goto :eof
)
for /f "usebackq delims=" %%D in (`dir /b /o-n "%LOCALAPPDATA%\Programs\Python\Python3*" 2^>nul`) do (
  if exist "%LOCALAPPDATA%\Programs\Python\%%D\python.exe" (
    "%LOCALAPPDATA%\Programs\Python\%%D\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%LOCALAPPDATA%\Programs\Python\%%D\python.exe"
  )
)
if defined PYTHON_EXE goto :eof
for /f "usebackq delims=" %%D in (`dir /b /o-n "%ProgramFiles%\Python3*" 2^>nul`) do (
  if exist "%ProgramFiles%\%%D\python.exe" (
    "%ProgramFiles%\%%D\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%ProgramFiles%\%%D\python.exe"
  )
)
if defined PYTHON_EXE goto :eof
for /d %%D in ("%USERPROFILE%\.workbuddy\binaries\python\versions\*") do (
  if exist "%%D\python.exe" (
    "%%D\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%%D\python.exe"
  )
)
if defined PYTHON_EXE goto :eof
for %%P in (python.exe) do set "TRY=%%~$PATH:P"
if defined TRY (
  "%TRY%" --version >nul 2>&1
  if not errorlevel 1 set "PYTHON_EXE=%TRY%"
)
goto :eof
