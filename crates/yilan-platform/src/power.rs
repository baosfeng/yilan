//! 电源与休眠状态：面板刷新在休眠时暂停。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Active,
    Locked,
    Sleeping,
}

impl PowerState {
    /// 锁屏或休眠时暂停周期采样。
    pub fn should_pause_sampling(self) -> bool {
        !matches!(self, PowerState::Active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_active_keeps_sampling() {
        assert!(!PowerState::Active.should_pause_sampling());
        assert!(PowerState::Locked.should_pause_sampling());
        assert!(PowerState::Sleeping.should_pause_sampling());
    }
}
