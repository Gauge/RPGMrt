/* Launcher stub for smoke item 5b: starts GameMain.exe beside itself with the
   same arguments, then exits, like a launcher or a game that restarts itself.
   Build: x86_64-w64-mingw32-gcc -O2 -municode -o Game.exe launcher-stub.c */
#include <windows.h>
#include <wchar.h>
int wmain(void) {
    wchar_t exe[MAX_PATH], cmd[32768];
    GetModuleFileNameW(NULL, exe, MAX_PATH);
    wchar_t *slash = wcsrchr(exe, L'\\'); wcscpy(slash + 1, L"GameMain.exe");
    const wchar_t *line = GetCommandLineW();
    /* skip argv[0] */
    if (*line == L'"') { line = wcschr(line + 1, L'"'); line = line ? line + 1 : L""; }
    else { while (*line && *line != L' ') line++; }
    swprintf(cmd, 32768, L"\"%ls\"%ls", exe, line);
    STARTUPINFOW si = { sizeof si }; PROCESS_INFORMATION pi;
    if (!CreateProcessW(exe, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) return 1;
    CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
    Sleep(1500);
    return 0;
}
