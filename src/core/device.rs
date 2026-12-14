//! USB Player discovery state. Only a successful authenticated ping proves readiness.
use super::usbmux::Pairing;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Ready,
    NotRunning,
    Unresponsive,
    Unreachable,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Pong,
    Refused,
    Timeout,
    Disconnected,
    Unpaired,
    Unauthorized,
    Transport,
}

impl Reason {
    pub fn state(self) -> State {
        match self {
            Self::Pong => State::Ready,
            Self::Refused => State::NotRunning,
            Self::Timeout => State::Unresponsive,
            Self::Disconnected | Self::Unpaired | Self::Unauthorized | Self::Transport => {
                State::Unreachable
            }
        }
    }
    pub fn guidance(self) -> &'static str {
        match self {
            Self::Pong=>"Authenticated Player replied.",
            Self::Refused=>"No listener found. Install or open the signed development app.",
            Self::Timeout=>"No reply. The app may be suspended. Unlock the phone and bring it to the foreground.",
            Self::Disconnected=>"Connect the selected iPhone over USB.",
            Self::Unpaired=>"Unlock the iPhone and trust this computer.",
            Self::Unauthorized=>"Check the project and reinstall the matching signed development build.",
            Self::Transport=>"Check the USB connection and usbmuxd service.",
        }
    }
}

pub fn blocked(pairing: Option<Pairing>) -> Option<Reason> {
    match pairing {
        None => Some(Reason::Disconnected),
        Some(Pairing::Unpaired) => Some(Reason::Unpaired),
        Some(Pairing::Unknown | Pairing::Paired) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observations_do_not_infer_exit_or_trust() {
        assert_eq!(blocked(None), Some(Reason::Disconnected));
        assert_eq!(blocked(Some(Pairing::Unpaired)), Some(Reason::Unpaired));
        for p in [Pairing::Paired, Pairing::Unknown] {
            assert_eq!(blocked(Some(p)), None);
        }
        assert_eq!(Reason::Pong.state(), State::Ready);
        assert_eq!(Reason::Refused.state(), State::NotRunning);
        assert_eq!(Reason::Timeout.state(), State::Unresponsive);
        assert_eq!(Reason::Unpaired.state(), State::Unreachable);
        assert_eq!(Reason::Unauthorized.state(), State::Unreachable);
        assert_eq!(Reason::Disconnected.state(), State::Unreachable);
        assert_eq!(
            serde_json::to_string(&State::NotRunning).unwrap(),
            r#""not-running""#
        );
    }
}
