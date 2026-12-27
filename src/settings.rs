//! 설정 파일 로드/저장 (%APPDATA%\session-janitor\config.json)

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomSource {
    pub name: String,
    pub path: String,
    /// 빈 문자열이면 폴더 바로 아래 항목(Children), "*.jsonl" 같은 확장자면 재귀 검색
    #[serde(default)]
    pub pattern: String,
    /// 이 소스 사용 여부
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 미사용 기준 일수 (기본 30일)
    pub days: u32,
    /// 매일 자동 스캔 시각 (시, 기본 새벽 4시)
    pub hour: u32,
    /// 데스크톱 앱/도구의 캐시 정리 항목 포함
    pub include_caches: bool,
    /// 폴더 세션의 GitHub 푸시 상태 검사 (git)
    pub git_check: bool,
    /// 삭제 시 영구 삭제 대신 휴지통 사용
    pub use_trash: bool,
    /// Windows 시작 시 자동 실행 (레지스트리 Run 키)
    pub autostart: bool,
    /// 비활성화된 도구 id 목록
    pub disabled_tools: Vec<String>,
    /// 사용자 지정 검색 폴더
    pub custom_sources: Vec<CustomSource>,
    /// 첫 실행 시 창을 한 번 표시했는가
    pub first_run_done: bool,
    /// 새벽 예약 스캔 후 안전 조건을 만족하는 항목 자동 삭제
    pub auto_clean: bool,
    /// 자동 정리에 git 없는 파일 세션(jsonl 등)도 포함
    pub auto_clean_files: bool,
    /// 예약 스캔/자동 정리 후 Windows 풍선 알림
    pub scheduled_notify: bool,
    /// 사용자가 📌 고정한 항목 id(경로) — 목록·삭제·자동 정리에서 제외
    pub protected_ids: Vec<String>,
    /// UI 테마 ("system" | "light" | "dark")
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
}

fn default_theme_mode() -> String {
    "system".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            days: 30,
            hour: 4,
            include_caches: true,
            git_check: true,
            use_trash: false,
            autostart: false,
            disabled_tools: Vec::new(),
            custom_sources: Vec::new(),
            first_run_done: false,
            auto_clean: false,
            auto_clean_files: false,
            scheduled_notify: true,
            protected_ids: Vec::new(),
            theme_mode: default_theme_mode(),
        }
    }
}

impl Settings {
    /// 항목이 📌 보호 중인가.
    pub fn is_protected(&self, id: &str) -> bool {
        self.protected_ids.iter().any(|p| p == id)
    }

    pub fn set_protected(&mut self, id: &str, protected: bool) {
        if protected {
            if !self.is_protected(id) {
                self.protected_ids.push(id.to_string());
            }
        } else {
            self.protected_ids.retain(|p| p != id);
        }
    }
}

impl Settings {
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("SESSION_JANITOR_HOME")
            .filter(|v| !v.is_empty())
            .map(|h| PathBuf::from(h).join("AppData").join("Roaming"))
            .or_else(dirs::config_dir)?;
        Some(base.join("session-janitor").join("config.json"))
    }

    pub fn load() -> Settings {
        match Self::config_path().and_then(|p| std::fs::read_to_string(p).ok()) {
            Some(txt) => serde_json::from_str(&txt).unwrap_or_default(),
            None => Settings::default(),
        }
    }

    pub fn save(&self) {
        if let Some(path) = Self::config_path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(path, json);
            }
        }
    }

    pub fn is_tool_enabled(&self, id: &str) -> bool {
        !self.disabled_tools.iter().any(|d| d == id)
    }

    pub fn set_tool_enabled(&mut self, id: &str, enabled: bool) {
        if enabled {
            self.disabled_tools.retain(|d| d != id);
        } else if !self.disabled_tools.iter().any(|d| d == id) {
            self.disabled_tools.push(id.to_string());
        }
    }

    pub fn cutoff_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.days as u64 * 86_400)
    }
}
