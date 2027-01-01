@echo off
rem =============================================================================
rem EH3D-COMMON - test.bat
rem Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
rem GPL-3.0-or-later - see LICENSE
rem =============================================================================
rem The checks of the Rust CI: the format, the lints and the tests. The version is never changed.
cd /d "%~dp0"
cargo fmt --all --check && cargo ci-lint && cargo ci-test
exit /b %ERRORLEVEL%
