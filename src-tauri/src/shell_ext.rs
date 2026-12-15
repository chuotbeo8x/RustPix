#[cfg(windows)]
mod win_impl {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    const KEYS: [&str; 3] = [
        r"HKCU\Software\Classes\SystemFileAssociations\image\shell\RustPix",
        r"HKCU\Software\Classes\Directory\shell\RustPix",
        r"HKCU\Software\Classes\Directory\Background\shell\RustPix",
    ];

    fn run_reg(args: &[&str]) -> Result<(), String> {
        let output = Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Không thể chạy reg.exe: {e}"))?;

        if output.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let msg = if err.is_empty() {
                String::from_utf8_lossy(&output.stdout).trim().to_string()
            } else {
                err
            };
            Err(format!("Lỗi cập nhật Registry Explorer: {msg}"))
        }
    }

    pub fn is_installed() -> bool {
        let cmd_key = format!("{}\\command", KEYS[0]);
        let Ok(output) = Command::new("reg")
            .args(["query", &cmd_key, "/ve"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return false;
        };
        if !output.status.success() {
            return false;
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let exe_norm = crate::processor::normalize_compare_path(&exe)
            .to_string_lossy()
            .to_ascii_lowercase();
        let stdout_lower = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
        stdout_lower.contains(&exe_norm)
    }

    pub fn install(menu_label: Option<&str>) -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Không xác định được đường dẫn exe: {e}"))?;
        let exe_str = exe.to_string_lossy().to_string();
        let label = menu_label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Optimize with RustPix");

        for (idx, key) in KEYS.iter().enumerate() {
            let arg_target = if idx == 2 { "%V" } else { "%1" };
            let cmd_val = format!("\"{exe_str}\" --gui-optimize \"{arg_target}\"");
            let cmd_key = format!("{key}\\command");

            run_reg(&["add", key, "/ve", "/t", "REG_SZ", "/d", label, "/f"])?;
            run_reg(&[
                "add", key, "/v", "Icon", "/t", "REG_SZ", "/d", &exe_str, "/f",
            ])?;
            run_reg(&["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", &cmd_val, "/f"])?;
        }
        Ok(())
    }

    pub fn uninstall() -> Result<(), String> {
        for key in KEYS {
            let _ = Command::new("reg")
                .args(["delete", key, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod win_impl {
    pub fn is_installed() -> bool {
        false
    }

    pub fn install(_menu_label: Option<&str>) -> Result<(), String> {
        Err("Menu chuột phải Explorer chỉ khả dụng trên Windows.".to_string())
    }

    pub fn uninstall() -> Result<(), String> {
        Ok(())
    }
}

pub fn is_context_menu_installed() -> bool {
    win_impl::is_installed()
}

pub fn install_context_menu_with_label(label: Option<&str>) -> Result<(), String> {
    win_impl::install(label)
}

#[allow(dead_code)]
pub fn install_context_menu() -> Result<(), String> {
    win_impl::install(None)
}

pub fn uninstall_context_menu() -> Result<(), String> {
    win_impl::uninstall()
}
