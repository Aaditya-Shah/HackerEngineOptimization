//! HEO installer for Windows. Installs for the current user only (no administrator rights needed):
//! %LOCALAPPDATA%\Programs\HEO, Start menu and desktop shortcuts, an entry in Settings > Apps with an
//! uninstaller, and (optionally) the folder on the user's PATH so `heo` works in any terminal.
//! Your HEO data (%APPDATA%\HEO) is never touched unless you pass --remove-data when uninstalling.

#[cfg(windows)]
mod win {
    use std::{env, fs, io::{self, Write}, path::{Path, PathBuf}, process::Command};

    const HEO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/heo.exe"));
    const DESKTOP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/heo-desktop.exe"));
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\HEO";
    const NAME: &str = "HEO - HackerEngineOptimization";

    fn install_dir() -> PathBuf { PathBuf::from(env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("Programs").join("HEO") }
    fn start_menu() -> PathBuf { PathBuf::from(env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs") }
    fn desktop() -> PathBuf { PathBuf::from(env::var("USERPROFILE").unwrap_or_default()).join("Desktop") }
    fn data_dir() -> PathBuf { PathBuf::from(env::var("APPDATA").unwrap_or_default()).join("HEO") }

    fn ps(script: &str) -> bool {
        Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).status().map(|s| s.success()).unwrap_or(false)
    }
    fn psq(s: &Path) -> String { s.display().to_string().replace('\'', "''") }

    fn shortcut(lnk: &Path, target: &Path, desc: &str) -> bool {
        ps(&format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Description='{}';$s.Save()",
            psq(lnk), psq(target), psq(target.parent().unwrap()), psq(target), desc.replace('\'', "''")))
    }

    fn reg(name: &str, kind: &str, data: &str) -> bool {
        Command::new("reg").args(["add", KEY, "/v", name, "/t", kind, "/d", data, "/f"]).output().map(|o| o.status.success()).unwrap_or(false)
    }

    fn path_add(dir: &Path) -> bool {
        ps(&format!("$d='{}';$p=[Environment]::GetEnvironmentVariable('Path','User');if(-not $p){{$p=''}};$parts=$p.Split(';')|Where-Object{{$_ -ne ''}};if($parts -notcontains $d){{[Environment]::SetEnvironmentVariable('Path',(($parts+$d) -join ';'),'User')}}", psq(dir)))
    }
    fn path_remove(dir: &Path) -> bool {
        ps(&format!("$d='{}';$p=[Environment]::GetEnvironmentVariable('Path','User');if($p){{[Environment]::SetEnvironmentVariable('Path',(($p.Split(';')|Where-Object{{$_ -ne '' -and $_ -ne $d}}) -join ';'),'User')}}", psq(dir)))
    }

    fn running() -> bool {
        Command::new("tasklist").args(["/FI", "IMAGENAME eq heo-desktop.exe", "/NH"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("heo-desktop.exe")).unwrap_or(false)
    }

    fn pause(quiet: bool) { if !quiet { print!("\nPress Enter to close..."); let _ = io::stdout().flush(); let mut s = String::new(); let _ = io::stdin().read_line(&mut s); } }

    pub fn main() {
        let args: Vec<String> = env::args().skip(1).map(|a| a.to_lowercase()).collect();
        let has = |f: &[&str]| args.iter().any(|a| f.contains(&a.as_str()));
        let quiet = has(&["/s", "--silent", "-s"]);
        let r = if has(&["--uninstall", "/uninstall", "-u"]) { uninstall(quiet, has(&["--remove-data"]), has(&["--from-temp"])) }
            else if has(&["--help", "-h", "/?"]) { println!("heo-setup [--silent] [--no-desktop-shortcut] [--no-path] [--no-launch]\nheo-setup --uninstall [--remove-data] [--silent]"); Ok(()) }
            else { install(quiet, !has(&["--no-desktop-shortcut"]), !has(&["--no-path"]), !has(&["--no-launch"]) && !quiet) };
        match r {
            Ok(()) => pause(quiet),
            Err(e) => { eprintln!("\nSetup stopped: {e}"); pause(quiet); std::process::exit(1); }
        }
    }

    fn install(quiet: bool, desk: bool, path: bool, launch: bool) -> Result<(), String> {
        if HEO.is_empty() || DESKTOP.is_empty() { return Err("this installer was built without the HEO programs inside it".into()); }
        let dir = install_dir();
        if !quiet { println!("Installing {NAME} {VERSION}\n  into {}\n  (just for you; no administrator rights needed)\n", dir.display()); }
        if running() { return Err("HEO is open. Close it, then run setup again.".into()); }
        fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        let step = |m: &str| if !quiet { println!("  ✓ {m}"); };
        fs::write(dir.join("heo.exe"), HEO).map_err(|e| format!("could not write heo.exe: {e}"))?;
        fs::write(dir.join("heo-desktop.exe"), DESKTOP).map_err(|e| format!("could not write heo-desktop.exe: {e}"))?;
        let me = env::current_exe().map_err(|e| e.to_string())?;
        let un = dir.join("Uninstall HEO.exe");
        if me != un { fs::copy(&me, &un).map_err(|e| format!("could not copy the uninstaller: {e}"))?; }
        step("Copied HEO, the HEO command-line tool and the uninstaller");
        let app = dir.join("heo-desktop.exe");
        if shortcut(&start_menu().join("HEO.lnk"), &app, "HEO - SEO, AEO and GEO") { step("Added HEO to the Start menu"); } else if !quiet { println!("  ! Could not add the Start menu shortcut"); }
        if desk { if shortcut(&desktop().join("HEO.lnk"), &app, "HEO - SEO, AEO and GEO") { step("Added a desktop shortcut"); } }
        let size_kb = ((HEO.len() + DESKTOP.len() + fs::metadata(&un).map(|m| m.len() as usize).unwrap_or(0)) / 1024).to_string();
        let ok = reg("DisplayName", "REG_SZ", NAME) && reg("DisplayVersion", "REG_SZ", VERSION) && reg("Publisher", "REG_SZ", "Aaditya Shah")
            && reg("InstallLocation", "REG_SZ", &dir.display().to_string()) && reg("DisplayIcon", "REG_SZ", &format!("{},0", app.display()))
            && reg("UninstallString", "REG_SZ", &format!("\"{}\" --uninstall", un.display())) && reg("QuietUninstallString", "REG_SZ", &format!("\"{}\" --uninstall --silent", un.display()))
            && reg("URLInfoAbout", "REG_SZ", "https://github.com/Aaditya-Shah/HackerEngineOptimization") && reg("NoModify", "REG_DWORD", "1") && reg("NoRepair", "REG_DWORD", "1")
            && reg("EstimatedSize", "REG_DWORD", &size_kb);
        if ok { step("Listed HEO in Settings > Apps (uninstall from there)"); } else if !quiet { println!("  ! Could not add the Settings > Apps entry; uninstall with \"Uninstall HEO.exe\" in the install folder"); }
        if path { if path_add(&dir) { step("Added the `heo` command to your PATH (open a new terminal to use it)"); } }
        if !quiet { println!("\nDone. Your data stays in {}.", data_dir().display()); }
        if launch { let _ = Command::new(&app).current_dir(&dir).spawn(); if !quiet { println!("Starting HEO..."); } }
        Ok(())
    }

    fn uninstall(quiet: bool, remove_data: bool, from_temp: bool) -> Result<(), String> {
        let dir = install_dir();
        let me = env::current_exe().map_err(|e| e.to_string())?;
        // Windows can't delete a running program, so run a temporary copy that removes the install folder.
        if !from_temp && me.starts_with(&dir) {
            let tmp = env::temp_dir().join(format!("heo-uninstall-{}.exe", std::process::id()));
            fs::copy(&me, &tmp).map_err(|e| e.to_string())?;
            let mut a = vec!["--uninstall".to_string(), "--from-temp".to_string()];
            if quiet { a.push("--silent".into()); } if remove_data { a.push("--remove-data".into()); }
            Command::new(&tmp).args(&a).spawn().map_err(|e| e.to_string())?;
            std::process::exit(0);
        }
        if !quiet {
            if remove_data { print!("Remove {NAME} and delete your HEO data in {}? [y/N] ", data_dir().display()); }
            else { print!("Remove {NAME} from this computer? Your data in {} is kept. [y/N] ", data_dir().display()); }
            let _ = io::stdout().flush(); let mut s = String::new(); let _ = io::stdin().read_line(&mut s);
            if !s.trim().eq_ignore_ascii_case("y") { println!("Nothing was removed."); return Ok(()); }
        }
        if running() { return Err("HEO is open. Close it, then uninstall again.".into()); }
        std::thread::sleep(std::time::Duration::from_millis(800));
        let _ = fs::remove_file(start_menu().join("HEO.lnk"));
        let _ = fs::remove_file(desktop().join("HEO.lnk"));
        let _ = Command::new("reg").args(["delete", KEY, "/f"]).output();
        path_remove(&dir);
        let mut leftover = false;
        for f in ["heo.exe", "heo-desktop.exe", "Uninstall HEO.exe"] { let p = dir.join(f); if p.exists() && fs::remove_file(&p).is_err() { leftover = true; } }
        let _ = fs::remove_dir(&dir);
        if remove_data { let _ = fs::remove_dir_all(data_dir()); }
        if !quiet {
            println!("HEO was removed.{}", if leftover { format!(" Some files in {} were in use; delete that folder after a restart.", dir.display()) } else { String::new() });
            if !remove_data { println!("Your projects and settings are still in {} if you reinstall.", data_dir().display()); }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn main() { win::main() }

#[cfg(not(windows))]
fn main() {
    eprintln!("heo-setup is the Windows installer. On Linux and macOS, unzip HEO and run ./heo-desktop or ./heo.");
    std::process::exit(1);
}
