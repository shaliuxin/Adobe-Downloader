@echo off
setlocal EnableExtensions
cd /d "%~dp0"

echo ============================================================
echo  Adobe Downloader (Windows) - One-click Environment Setup
echo ============================================================
echo.

call :find_python
if not defined PYTHON_EXE (
  echo [ERROR] Python 3.8+ was not found.
  echo Install Python from https://www.python.org/downloads/ and check "Add Python to PATH",
  echo or run this script with an explicit Python 3.12/3.13 installation.
  echo.
  pause
  exit /b 1
)

echo Using Python: %PYTHON_EXE%
echo.

"%PYTHON_EXE%" setup_env.py --install --with-adobe %*
if errorlevel 1 (
  echo.
  echo Setup finished with errors. See messages above.
  pause
  exit /b 1
)
exit /b 0

:find_python
set "PYTHON_EXE="
rem 1) Official Windows Python launcher
py -3 --version >nul 2>&1
if not errorlevel 1 (
  for /f "delims=" %%P in ('py -3 -c "import sys; print(sys.executable)" 2^>nul') do set "PYTHON_EXE=%%P"
  if defined PYTHON_EXE goto :eof
)

rem 2) Common per-user Python installations (newest first)
for /f "usebackq delims=" %%D in (`dir /b /o-n "%LOCALAPPDATA%\Programs\Python\Python3*" 2^>nul`) do (
  if exist "%LOCALAPPDATA%\Programs\Python\%%D\python.exe" (
    "%LOCALAPPDATA%\Programs\Python\%%D\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%LOCALAPPDATA%\Programs\Python\%%D\python.exe"
  )
)
if defined PYTHON_EXE goto :eof

rem 3) Machine-wide Python installations
for /f "usebackq delims=" %%D in (`dir /b /o-n "%ProgramFiles%\Python3*" 2^>nul`) do (
  if exist "%ProgramFiles%\%%D\python.exe" (
    "%ProgramFiles%\%%D\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%ProgramFiles%\%%D\python.exe"
  )
)
if defined PYTHON_EXE goto :eof

rem 4) WorkBuddy bundled Python
for /d %%D in ("%USERPROFILE%\.workbuddy\binaries\python\versions\*") do (
  if exist "%%D\python.exe" (
    "%%D\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%%D\python.exe"
  )
)
if defined PYTHON_EXE goto :eof

rem 5) PATH python (reject Microsoft Store stub, which returns 9009)
for %%P in (python.exe) do set "TRY=%%~$PATH:P"
if defined TRY (
  "%TRY%" --version >nul 2>&1
  if not errorlevel 1 set "PYTHON_EXE=%TRY%"
)
goto :eof
