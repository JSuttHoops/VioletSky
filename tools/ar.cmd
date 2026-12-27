@echo off
if not defined VIOLETSKY_ZIG set "VIOLETSKY_ZIG=%~dp0..\build\toolchain\ziglang\zig.exe"
"%VIOLETSKY_ZIG%" ar %*
