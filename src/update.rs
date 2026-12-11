//! Self-update from GitHub releases. Uses the `curl.exe` that ships with Windows 10+,
//! so no TLS stack is compiled into the binary.

use crate::win::{exe_path, hidden_command};
use std::path::{Path, PathBuf};

pub const REPO: &str = "alfablac/volscroll-rust";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

pub fn releases_url() -> String {
    format!("https://github.com/{REPO}/releases")
}

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub prerelease: bool,
    pub asset_url: Option<String>,
    pub html_url: String,
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = hidden_command("curl.exe")
        .args(["-sSfL", "--max-time", "60", "-H", "User-Agent: volscroll", "-H", "Accept: application/vnd.github+json"])
        .args(args)
        .output()
        .map_err(|e| format!("could not run curl.exe: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn latest() -> Result<Release, String> {
    let body = curl(&[&format!("https://api.github.com/repos/{REPO}/releases/latest")])?;
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("no releases published yet")?.to_string();
    // Releases carry both the portable `volscroll.exe` and `volscroll-setup-<ver>.exe`;
    // self-update swaps the executable in place, so it wants the portable one.
    let urls: Vec<&str> = v["assets"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x["browser_download_url"].as_str()).collect())
        .unwrap_or_default();
    let asset_url = urls
        .iter()
        .find(|u| u.to_ascii_lowercase().ends_with("/volscroll.exe"))
        .or_else(|| {
            urls.iter().find(|u| {
                let l = u.to_ascii_lowercase();
                l.ends_with(".exe") && !l.contains("setup")
            })
        })
        .map(|u| u.to_string());
    Ok(Release {
        tag,
        prerelease: v["prerelease"].as_bool().unwrap_or(false),
        asset_url,
        html_url: v["html_url"].as_str().map(str::to_string).unwrap_or_else(releases_url),
    })
}

fn parse(v: &str) -> Vec<u64> {
    v.trim_start_matches(['v', 'V']).split(['.', '-', '+']).map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(tag: &str, current: &str) -> bool {
    let (a, b) = (parse(tag), parse(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn download(url: &str) -> Result<PathBuf, String> {
    let dest = std::env::temp_dir().join("volscroll-update.exe");
    let _ = std::fs::remove_file(&dest);
    curl(&["-o", &dest.to_string_lossy(), url])?;
    let len = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if len < 100_000 {
        return Err("downloaded file looks incomplete".into());
    }
    Ok(dest)
}

/// Write and start a batch file that waits for this program to exit, swaps the
/// executable and starts the new version with the `updated` argument.
pub fn install_and_restart(new_exe: &Path) -> Result<(), String> {
    let me = exe_path();
    let bat = std::env::temp_dir().join("volscroll-update.cmd");
    let script = format!(
        "@echo off\r\nset n=0\r\n:wait\r\nping -n 2 127.0.0.1 >nul\r\nset /a n+=1\r\nif %n% gtr 60 goto end\r\n\
         move /y \"{new}\" \"{me}\" >nul 2>&1 || goto wait\r\nstart \"\" \"{me}\" updated\r\n:end\r\ndel \"%~f0\"\r\n",
        new = new_exe.display(),
        me = me.display()
    );
    std::fs::write(&bat, script).map_err(|e| e.to_string())?;
    hidden_command("cmd.exe").args(["/c", &bat.to_string_lossy()]).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::is_newer("v1.0.1", "1.0.0"));
        assert!(super::is_newer("2.0", "1.9.9"));
        assert!(!super::is_newer("v1.0.0", "1.0.0"));
        assert!(!super::is_newer("0.9.0", "1.0.0"));
    }
}
