//! How often one address may do something. Kept in memory: a restart starts from zero.

use crate::error::{Error, Result};
use baihu_core::time::MINUTE;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    FailedSignIn,
    Egg,
    Message,
    Reaction,
    Visit,
    Presence,
    Search,
}

impl Action {
    /// Times allowed, and within how many milliseconds.
    fn allowance(self) -> (u32, i64) {
        match self {
            Self::FailedSignIn => (5, 15 * MINUTE),
            Self::Message => (3, 10 * MINUTE),
            Self::Egg => (20, MINUTE),
            Self::Reaction => (30, MINUTE),
            Self::Visit => (60, MINUTE),
            Self::Presence => (60, MINUTE),
            Self::Search => (90, MINUTE),
        }
    }
}

const MOST_ENTRIES: usize = 20_000;

#[derive(Default)]
pub struct Limits(Mutex<HashMap<(Action, IpAddr), (u32, i64)>>);

/// One household usually has a whole /64 of IPv6 addresses.
fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) >> 64 << 64)),
        v4 @ IpAddr::V4(_) => v4,
    }
}

impl Limits {
    /// Fails when the address has used up its allowance.
    pub fn check(&self, action: Action, address: IpAddr, now: i64) -> Result<()> {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (most, _) = action.allowance();
        match entries.get(&(action, network(address))) {
            Some((count, until)) if *until > now && *count >= most => {
                let minutes = (until - now + MINUTE - 1) / MINUTE;
                Err(Error::too_many(format!("太快了，請等 {minutes} 分鐘再試。")))
            }
            _ => Ok(()),
        }
    }

    pub fn count(&self, action: Action, address: IpAddr, now: i64) {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (_, window) = action.allowance();
        if entries.len() >= MOST_ENTRIES {
            entries.retain(|_, (_, until)| *until > now);
        }
        if entries.len() >= MOST_ENTRIES {
            entries.clear();
        }
        let entry = entries.entry((action, network(address))).or_insert((0, now + window));
        if entry.1 <= now {
            *entry = (0, now + window);
        }
        entry.0 += 1;
    }

    pub fn take(&self, action: Action, address: IpAddr, now: i64) -> Result<()> {
        self.check(action, address, now)?;
        self.count(action, address, now);
        Ok(())
    }

    pub fn forget(&self, action: Action, address: IpAddr) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&(action, network(address)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_a_few_then_waits() {
        let limits = Limits::default();
        let (a, b): (IpAddr, IpAddr) = ("1.1.1.1".parse().unwrap(), "2.2.2.2".parse().unwrap());
        for _ in 0..3 {
            limits.take(Action::Message, a, 0).unwrap();
        }
        assert!(limits.take(Action::Message, a, MINUTE).unwrap_err().message.contains("9 分鐘"));
        assert!(limits.take(Action::Message, b, 0).is_ok() && limits.take(Action::Reaction, a, 0).is_ok());
        assert!(limits.take(Action::Message, a, 10 * MINUTE).is_ok());
        limits.forget(Action::Message, a);
        assert!(limits.check(Action::Message, a, 10 * MINUTE).is_ok());
    }

    #[test]
    fn a_household_counts_as_one() {
        let limits = Limits::default();
        for last in 1..=5 {
            limits.count(Action::FailedSignIn, format!("2001:db8::{last}").parse().unwrap(), 0);
        }
        assert!(limits.check(Action::FailedSignIn, "2001:db8::abcd".parse().unwrap(), 1).is_err());
        assert!(limits.check(Action::FailedSignIn, "2001:db8:0:1::1".parse().unwrap(), 1).is_ok());
    }
}
