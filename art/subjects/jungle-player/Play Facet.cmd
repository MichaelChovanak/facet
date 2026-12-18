@echo off
setlocal
cd /d "%~dp0"
title Facet - Jungle player gallery
echo.
echo    FACET    /    JUNGLE PLAYER GALLERY
echo.
echo    1   Both characters
echo    2   Coral Runner
echo    3   Canopy Gatherer
echo    4   Rear view
echo    5   Coral Runner - move arms
echo    6   Canopy Gatherer - move arms
echo    7   Both on open ground
echo    8   Both at 10 meters
echo.
echo    Click to look around. WASD to walk. F to fly. Esc releases the mouse.
echo    Close the game window to return here.
:choose
echo.
choice /C 12345678Q /N /M "    Choose 1-8 or Q to quit.  "
set "selection=%errorlevel%"
if %selection% GEQ 9 exit /b 0
if %selection% LEQ 0 exit /b 0
set "distance=2.24"
if %selection%==1 set "view=Pair"
if %selection%==2 set "view=Runner"
if %selection%==3 set "view=Gatherer"
if %selection%==4 set "view=Back"
if %selection%==5 set "view=WaveRunner"
if %selection%==6 set "view=WaveGatherer"
if %selection%==7 set "view=Studio"
if %selection%==8 set "view=Pair"
if %selection%==8 set "distance=10"
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0preview.ps1" -View %view% -Distance %distance%
goto choose
