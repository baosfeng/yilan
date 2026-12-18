//! 口令锁屏运行态（M16.4 · G9 阶段 A）：原子锁标志 + 最近活动 + 退避闸门。
//!
//! 不知道设置从哪来（enabled / timeout 由命令层传入），不碰 UI；文件读写委托 `PasscodeStore`。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[cfg(test)]
use yilan_core::clipboard::lock::passcode_problem;
use yilan_core::clipboard::lock::{clamp_timeout, should_auto_lock};
use yilan_core::clipboard::{ClipLockResult, ClipLockStatus, LockGate};
use yilan_store::lock::{ClipKey, PasscodeStore};

pub struct LockRuntime {
    store: Option<PasscodeStore>,
    locked: AtomicBool,
    last_activity: Mutex<f64>,
    gate: Mutex<LockGate>,
}

impl LockRuntime {
    /// `initially_locked`：启动时 `lockEnabled && has_passcode` 即锁。
    pub fn new(store: Option<PasscodeStore>, initially_locked: bool, now: f64) -> Self {
        Self {
            store,
            locked: AtomicBool::new(initially_locked),
            last_activity: Mutex::new(now),
            gate: Mutex::new(LockGate::default()),
        }
    }

    pub fn has_passcode(&self) -> bool {
        self.store.as_ref().is_some_and(|store| store.exists())
    }

    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::Relaxed)
    }

    fn set_locked(&self, value: bool) {
        self.locked.store(value, Ordering::Relaxed);
    }

    fn touch_at(&self, now: f64) {
        if let Ok(mut slot) = self.last_activity.lock() {
            *slot = now;
        }
    }

    fn retry_after(&self, now: f64) -> u64 {
        self.gate
            .lock()
            .map(|gate| gate.retry_after(now))
            .unwrap_or(0)
    }

    /// 用户有操作（前端事件节流调用）：未锁时刷新最近活动时间。
    pub fn touch(&self, now: f64) {
        if !self.is_locked() {
            self.touch_at(now);
        }
    }

    /// 当前状态并顺带结算自动锁：关闭 / 无口令 → 强制解锁；开启且空闲超时 → 置锁。
    pub fn status(&self, enabled: bool, timeout_secs: i64, now: f64) -> ClipLockStatus {
        let has_passcode = self.has_passcode();
        let timeout_secs = clamp_timeout(timeout_secs);
        let mut locked = self.is_locked();
        if !enabled || !has_passcode {
            if locked {
                self.set_locked(false);
                locked = false;
            }
        } else if !locked {
            let last = self.last_activity.lock().map(|slot| *slot).unwrap_or(now);
            if should_auto_lock(locked, enabled, has_passcode, last, now, timeout_secs) {
                self.set_locked(true);
                locked = true;
            }
        }
        ClipLockStatus {
            locked,
            enabled,
            has_passcode,
            timeout_secs,
            retry_after_secs: self.retry_after(now),
            encrypted: false,
            backup_path: None,
        }
    }

    /// 立即锁定：仅开启且有口令时生效。
    pub fn lock_now(&self, enabled: bool, timeout_secs: i64, now: f64) -> ClipLockStatus {
        if enabled && self.has_passcode() {
            self.set_locked(true);
        }
        self.status(enabled, timeout_secs, now)
    }

    /// 口令存储句柄（静态加密编排用：stage / clear / unlock 派生密钥）。
    pub fn passcode_store(&self) -> Option<&PasscodeStore> {
        self.store.as_ref()
    }

    /// 验证当前口令并返回静态加密密钥；失败走同一退避闸门。
    pub fn verify_current_key(&self, current: &str, now: f64) -> Result<ClipKey, ClipLockResult> {
        let retry = self.retry_after(now);
        if retry > 0 {
            return Err(ClipLockResult::failed(
                format!("请 {retry} 秒后再试"),
                retry,
            ));
        }
        let Some(store) = self.store.as_ref() else {
            return Err(ClipLockResult::failed("无法确定口令存储位置", 0));
        };
        let unlocked = match store.unlock(current) {
            Ok(value) => value,
            Err(err) => {
                eprintln!("yilan: 读取口令文件失败 {err}");
                None
            }
        };
        if let Some(key) = unlocked {
            Ok(key)
        } else {
            let delay = self
                .gate
                .lock()
                .map(|mut gate| gate.on_failure(now))
                .unwrap_or(0);
            if delay > 0 {
                Err(ClipLockResult::failed(
                    format!("口令错误，请 {delay} 秒后再试"),
                    delay,
                ))
            } else {
                Err(ClipLockResult::failed("口令错误", 0))
            }
        }
    }

    /// 验证当前口令；供设置 / 清除口令复用，走同一退避闸门。
    #[cfg(test)]
    fn verify_current(&self, current: &str, now: f64) -> Result<(), ClipLockResult> {
        self.verify_current_key(current, now).map(|_| ())
    }

    /// 设置 / 修改口令：已有口令先验 current；新口令长度合法才写文件。
    #[cfg(test)]
    pub fn set_passcode(&self, current: &str, next: &str, now: f64) -> ClipLockResult {
        if let Some(problem) = passcode_problem(next) {
            return ClipLockResult::failed(problem, 0);
        }
        let Some(store) = self.store.as_ref() else {
            return ClipLockResult::failed("无法确定口令存储位置", 0);
        };
        if store.exists() {
            if let Err(error) = self.verify_current(current, now) {
                return error;
            }
        }
        match store.set(next) {
            Ok(()) => {
                if let Ok(mut gate) = self.gate.lock() {
                    gate.on_success();
                }
                ClipLockResult::ok("口令已设置")
            }
            Err(err) => {
                eprintln!("yilan: 写入口令失败 {err}");
                ClipLockResult::failed(err, 0)
            }
        }
    }

    /// 清除口令：必须验当前口令；成功后解锁并清退避状态。
    #[cfg(test)]
    pub fn clear_passcode(&self, current: &str, now: f64) -> ClipLockResult {
        let Some(store) = self.store.as_ref() else {
            return ClipLockResult::failed("未设置口令", 0);
        };
        if !store.exists() {
            self.set_locked(false);
            return ClipLockResult::ok("未设置口令");
        }
        if let Err(error) = self.verify_current(current, now) {
            return error;
        }
        match store.clear() {
            Ok(()) => {
                self.set_locked(false);
                if let Ok(mut gate) = self.gate.lock() {
                    gate.on_success();
                }
                ClipLockResult::ok("口令已清除")
            }
            Err(err) => {
                eprintln!("yilan: 清除口令失败 {err}");
                ClipLockResult::failed(err, 0)
            }
        }
    }

    /// 解锁并返回静态加密密钥（未锁 / 失败时为 None）。
    pub fn unlock_with_key(&self, passcode: &str, now: f64) -> (ClipLockResult, Option<ClipKey>) {
        if !self.is_locked() {
            return (ClipLockResult::ok("已解锁"), None);
        }
        let retry = self.retry_after(now);
        if retry > 0 {
            return (
                ClipLockResult::failed(format!("请 {retry} 秒后再试"), retry),
                None,
            );
        }
        let Some(store) = self.store.as_ref() else {
            return (ClipLockResult::failed("未设置口令", 0), None);
        };
        let unlocked = match store.unlock(passcode) {
            Ok(value) => value,
            Err(err) => {
                eprintln!("yilan: 读取口令文件失败 {err}");
                None
            }
        };
        match unlocked {
            Some(key) if !passcode.is_empty() => {
                self.set_locked(false);
                if let Ok(mut gate) = self.gate.lock() {
                    gate.on_success();
                }
                self.touch_at(now);
                (ClipLockResult::ok("已解锁"), Some(key))
            }
            _ => {
                let delay = self
                    .gate
                    .lock()
                    .map(|mut gate| gate.on_failure(now))
                    .unwrap_or(0);
                let message = if delay > 0 {
                    format!("口令错误，请 {delay} 秒后再试")
                } else {
                    "口令错误".to_string()
                };
                (ClipLockResult::failed(message, delay), None)
            }
        }
    }

    /// 解锁：未锁直接成功；退避期内拒绝；口令正确才解锁并清零失败计数。
    #[cfg(test)]
    pub fn unlock(&self, passcode: &str, now: f64) -> ClipLockResult {
        self.unlock_with_key(passcode, now).0
    }

    /// 口令流程成功后的收尾：解锁、清退避、刷新活动时间（密码校验由命令层先行）。
    pub fn accept_unlocked(&self, now: f64) {
        self.set_locked(false);
        if let Ok(mut gate) = self.gate.lock() {
            gate.on_success();
        }
        self.touch_at(now);
    }

    /// 打开加密库失败时回到锁定态（口令虽然对，但库打不开）。
    pub fn relock(&self) {
        self.set_locked(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use yilan_store::lock::PasscodeStore;

    fn runtime(initially_locked: bool) -> (LockRuntime, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-lock-rt-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clipboard-lock.json");
        let store = PasscodeStore::with_iterations(&path, 100);
        (
            LockRuntime::new(Some(store), initially_locked, 1_000.0),
            path,
        )
    }

    #[test]
    fn boot_locked_unlocks_with_correct_passcode() {
        let (runtime, path) = runtime(false);
        assert!(runtime.set_passcode("", "open-sesame", 1_000.0).ok);
        // 模拟重启：新建运行时，初始锁状态由调用方按 enabled && has_passcode 决定。
        let store = PasscodeStore::with_iterations(&path, 100);
        let restarted = LockRuntime::new(Some(store), true, 2_000.0);
        let status = restarted.status(true, 300, 2_000.0);
        assert!(status.locked);
        assert!(status.has_passcode);
        let wrong = restarted.unlock("nope", 2_001.0);
        assert!(!wrong.ok);
        assert!(restarted.is_locked());
        let ok = restarted.unlock("open-sesame", 2_002.0);
        assert!(ok.ok);
        assert!(!restarted.is_locked());
    }

    #[test]
    fn wrong_passcode_backoff_blocks_then_recovers() {
        let (runtime, _) = runtime(false);
        runtime.set_passcode("", "1234", 1_000.0);
        assert!(runtime.lock_now(true, 300, 1_000.0).locked);
        for _ in 0..3 {
            let result = runtime.unlock("bad", 1_000.0);
            assert!(!result.ok);
            assert_eq!(result.retry_after_secs, 0);
        }
        let fourth = runtime.unlock("bad", 1_000.0);
        assert_eq!(fourth.retry_after_secs, 1);
        assert!(fourth.message.contains("1 秒"));
        // 退避期内即使口令正确也拒绝。
        let blocked = runtime.unlock("1234", 1_000.5);
        assert!(!blocked.ok);
        assert_eq!(blocked.retry_after_secs, 1);
        // 退避结束：正确口令解锁并清零计数。
        let ok = runtime.unlock("1234", 1_002.0);
        assert!(ok.ok);
        assert!(runtime.lock_now(true, 300, 1_002.0).locked);
        let fresh = runtime.unlock("bad", 1_003.0);
        assert_eq!(fresh.retry_after_secs, 0);
    }

    #[test]
    fn auto_lock_after_idle_timeout_and_touch_resets() {
        let (runtime, _) = runtime(false);
        runtime.set_passcode("", "pass-1234", 1_000.0);
        assert!(!runtime.status(true, 300, 1_299.0).locked);
        runtime.touch(1_100.0);
        assert!(!runtime.status(true, 300, 1_399.0).locked);
        assert!(runtime.status(true, 300, 1_400.0).locked);
        // 关闭开关 / 清掉口令后不再锁定。
        assert!(!runtime.status(false, 300, 9_999.0).locked);
    }

    #[test]
    fn no_passcode_or_disabled_never_locks() {
        let (runtime, _) = runtime(true);
        assert!(!runtime.status(true, 300, 9_999.0).locked);
        runtime.set_passcode("", "pass-1234", 1_000.0);
        assert!(!runtime.status(false, 300, 9_999.0).locked);
        assert!(runtime.has_passcode());
    }

    #[test]
    fn set_and_clear_require_current_passcode() {
        let (runtime, path) = runtime(false);
        assert!(runtime.set_passcode("", "pass-1234", 1_000.0).ok);
        // 已有口令后，current 错 → 新口令不生效。
        let bad = runtime.set_passcode("wrong", "new-pass", 1_000.0);
        assert!(!bad.ok);
        let still_old = PasscodeStore::with_iterations(&path, 100);
        assert!(still_old.verify("pass-1234").unwrap());
        // 新口令太短被拒绝。
        let short = runtime.set_passcode("pass-1234", "abc", 1_000.0);
        assert!(!short.ok);
        let changed = runtime.set_passcode("pass-1234", "new-pass", 1_000.0);
        assert!(changed.ok);
        assert!(still_old.verify("new-pass").unwrap());
        let wrong_clear = runtime.clear_passcode("pass-1234", 1_000.0);
        assert!(!wrong_clear.ok);
        assert!(runtime.has_passcode());
        let cleared = runtime.clear_passcode("new-pass", 1_000.0);
        assert!(cleared.ok);
        assert!(!runtime.has_passcode());
        assert!(!runtime.status(true, 300, 9_999.0).locked);
    }
}
