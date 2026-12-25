use std::path::PathBuf;
use std::process::Command;

#[cfg(target_os = "linux")]
fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_else(|_| ".".to_string())
}

fn parse_dialog_output(stdout: &[u8], success: bool) -> Option<PathBuf> {
    if !success {
        return None;
    }
    let text = String::from_utf8_lossy(stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

#[cfg(target_os = "linux")]
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>, String> {
    let home = home_dir();
    if let Ok(out) = Command::new("kdialog")
        .args(["--getexistingdirectory", &home, "--title", title])
        .output()
    {
        return Ok(parse_dialog_output(&out.stdout, out.status.success()));
    }
    if let Ok(out) = Command::new("zenity")
        .args([
            "--file-selection",
            "--directory",
            &format!("--title={title}"),
        ])
        .output()
    {
        return Ok(parse_dialog_output(&out.stdout, out.status.success()));
    }
    Err("No native file dialog available (install kdialog or zenity)".to_string())
}

#[cfg(target_os = "linux")]
pub fn pick_file(
    title: &str,
    filter_label: &str,
    ext_glob: &str,
) -> Result<Option<PathBuf>, String> {
    let home = home_dir();
    let kfilter = format!("{ext_glob} | {filter_label}");
    if let Ok(out) = Command::new("kdialog")
        .args(["--getopenfilename", &home, &kfilter, "--title", title])
        .output()
    {
        return Ok(parse_dialog_output(&out.stdout, out.status.success()));
    }
    let zfilter = format!("--file-filter={filter_label} | {ext_glob}");
    if let Ok(out) = Command::new("zenity")
        .args(["--file-selection", &zfilter, &format!("--title={title}")])
        .output()
    {
        return Ok(parse_dialog_output(&out.stdout, out.status.success()));
    }
    Err("No native file dialog available (install kdialog or zenity)".to_string())
}

#[cfg(target_os = "macos")]
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>, String> {
    let safe_title = title.replace('"', "");
    let script = format!("POSIX path of (choose folder with prompt \"{safe_title}\")");
    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("osascript failed: {e}"))?;
    Ok(parse_dialog_output(&out.stdout, out.status.success()))
}

#[cfg(target_os = "macos")]
pub fn pick_file(
    title: &str,
    _filter_label: &str,
    _ext_glob: &str,
) -> Result<Option<PathBuf>, String> {
    let safe_title = title.replace('"', "");
    let script = format!("POSIX path of (choose file with prompt \"{safe_title}\")");
    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("osascript failed: {e}"))?;
    Ok(parse_dialog_output(&out.stdout, out.status.success()))
}

#[cfg(target_os = "windows")]
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>, String> {
    let safe_title = title.replace('\'', "");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = '{safe_title}'; \
         if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.SelectedPath }}"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map_err(|e| format!("powershell failed: {e}"))?;
    Ok(parse_dialog_output(&out.stdout, out.status.success()))
}

#[cfg(target_os = "windows")]
pub fn pick_file(
    title: &str,
    filter_label: &str,
    ext_glob: &str,
) -> Result<Option<PathBuf>, String> {
    let safe_title = title.replace('\'', "");
    let safe_label = filter_label.replace('\'', "");
    let filter_ext = ext_glob.replace(' ', ";");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.OpenFileDialog; \
         $d.Title = '{safe_title}'; \
         $d.Filter = '{safe_label} ({filter_ext})|{filter_ext}|All Files (*.*)|*.*'; \
         if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map_err(|e| format!("powershell failed: {e}"))?;
    Ok(parse_dialog_output(&out.stdout, out.status.success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_selected_path_and_cancel() {
        assert_eq!(
            parse_dialog_output(b"/home/user/Music\n", true),
            Some(PathBuf::from("/home/user/Music"))
        );
        assert_eq!(parse_dialog_output(b"   \n", true), None);
        assert_eq!(parse_dialog_output(b"/ignored\n", false), None);
    }
}
