@echo off
setlocal
set "CLI=%LOCALAPPDATA%\Programs\OmniRecovery-0.3.17\OmniRecovery\OmniRecovery-cli.exe"
if exist "%~dp0OmniRecovery-cli.exe" set "CLI=%~dp0OmniRecovery-cli.exe"
if not exist "%CLI%" (
  echo Could not find OmniRecovery 0.3.17. Extract these files beside OmniRecovery-cli.exe.
  pause
  exit /b 1
)
for %%I in ("%CLI%") do set "KIT=%%~dpI"
set "REPORT=%TEMP%\OmniRecovery-recovery-%RANDOM%-%RANDOM%.json"
py -3 "%~dp0recovery-acceptance.py" "%CLI%" --engines --samsung-adb "%KIT%scrcpy\adb.exe" --report "%REPORT%"
set "RESULT=%ERRORLEVEL%"
if exist "%REPORT%" echo Report saved to "%REPORT%"
set "USBREPORT=%TEMP%\OmniRecovery-usb-%RANDOM%-%RANDOM%.json"
powershell.exe -NoProfile -File "%KIT%Test-OmniRecovery.ps1" -PackageRoot "%KIT%." -RequireSamsung -ReportPath "%USBREPORT%"
if errorlevel 1 set "RESULT=1"
if exist "%USBREPORT%" echo USB and desktop report saved to "%USBREPORT%"
pause
exit /b %RESULT%
