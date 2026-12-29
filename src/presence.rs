//! Where the user is: how long a desktop has been without input.

use std::cmp::Ordering;
use std::fmt;
use std::process::Command;
use std::time::Duration;

/// State of one desktop. The smallest one is where the user works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presence {
    pub locked: bool,
    /// `None` when the desktop environment does not tell.
    pub idle: Option<Duration>,
}

impl Presence {
    pub const UNKNOWN: Self = Self {
        locked: false,
        idle: None,
    };

    /// Ask GNOME on this machine.
    pub fn local() -> Self {
        let idle = gnome(
            "org.gnome.Mutter.IdleMonitor",
            "/org/gnome/Mutter/IdleMonitor/Core",
            "GetIdletime",
        );
        let locked = gnome(
            "org.gnome.ScreenSaver",
            "/org/gnome/ScreenSaver",
            "GetActive",
        );
        Self {
            locked: locked.as_deref() == Some("true"),
            idle: idle
                .and_then(|text| text.parse().ok())
                .map(Duration::from_millis),
        }
    }

    /// One line of text, read back by `decode`.
    pub fn encode(self) -> String {
        let locked = if self.locked { "locked" } else { "unlocked" };
        match self.idle {
            Some(idle) => format!("{locked}\t{}", idle.as_millis()),
            None => format!("{locked}\t"),
        }
    }

    pub fn decode(line: &str) -> Option<Self> {
        let (locked, idle) = line.split_once('\t')?;
        Some(Self {
            locked: match locked {
                "locked" => true,
                "unlocked" => false,
                _ => return None,
            },
            idle: match idle {
                "" => None,
                idle => Some(Duration::from_millis(idle.parse().ok()?)),
            },
        })
    }
}

impl Ord for Presence {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |presence: &Self| (presence.locked, presence.idle.unwrap_or(Duration::MAX));
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Presence {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Presence {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.idle.map(|idle| idle.as_secs()) {
            Some(seconds @ 0..120) => write!(f, "idle for {seconds} s")?,
            Some(seconds) => write!(f, "idle for {} min", seconds / 60)?,
            None => write!(f, "idle time unknown")?,
        }
        if self.locked {
            write!(f, ", locked")
        } else {
            Ok(())
        }
    }
}

/// Call a D-Bus method without arguments and return its only result.
fn gnome(service: &str, object: &str, method: &str) -> Option<String> {
    // The interface has the same name as the service.
    let output = Command::new("busctl")
        .args(["--user", "--timeout=1", "call"])
        .args([service, object, service, method])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    // The type comes first, as in "t 1234".
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.split_whitespace().nth(1)?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presence(locked: bool, seconds: u64) -> Presence {
        Presence {
            locked,
            idle: Some(Duration::from_secs(seconds)),
        }
    }

    #[test]
    fn unlocked_and_recently_used_comes_first() {
        let mut all = [
            presence(true, 1),
            Presence::UNKNOWN,
            presence(false, 900),
            presence(false, 5),
        ];
        all.sort();
        let expected = [
            presence(false, 5),
            presence(false, 900),
            Presence::UNKNOWN,
            presence(true, 1),
        ];
        assert_eq!(all, expected);
    }

    #[test]
    fn survives_the_wire() {
        for presence in [presence(true, 7), Presence::UNKNOWN] {
            assert_eq!(Presence::decode(&presence.encode()), Some(presence));
        }
        assert_eq!(Presence::decode("unknown request \"presence\""), None);
    }
}
