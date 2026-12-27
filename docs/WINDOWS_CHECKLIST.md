# First run on Windows

Perch was developed on a Mac. The Windows executable was cross-compiled and never started. The rules,
storage, workflows and Bash scripts were tested on the Mac. Everything below uses Windows itself and
still needs checking, on both Windows 10 and 11.

- [ ] Perch starts, shows its tray icon and opens Settings the first time
- [ ] `Alt+Space` opens and closes the launcher; the previous window gets the keyboard back
- [ ] Desktop and Store apps are listed with icons, and open; "Run as administrator" asks for permission
- [ ] Windows Settings pages open
- [ ] Files in the chosen folders are found, including one created while Perch runs
- [ ] Clipboard history records text, an image and files, and pastes each of them
- [ ] A password copied from a password manager is **not** recorded
- [ ] Snippets expand in Notepad, a browser and Word, also with Caps Lock and a non-US keyboard layout
- [ ] The clipboard is restored after an expansion
- [ ] Double-tapping the chosen key opens Perch with the keyboard in the search field
- [ ] PowerShell and batch workflows run without a console window
- [ ] Notifications, start at sign-in and the file dialogs work
- [ ] The launcher is sharp and centred on a second screen with different scaling
- [ ] Memory use and start time are acceptable
