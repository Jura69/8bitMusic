// SPDX-License-Identifier: GPL-3.0-or-later

use crate::decode::bit_perfect_status::NotBitPerfectReason;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EndpointVolumeIntegrity {
    #[default]
    NotMonitored,
    NotApplicable,
    Untouched,
    Unverified,
    Altered,
}

impl EndpointVolumeIntegrity {
    #[must_use]
    pub const fn reason(self) -> Option<NotBitPerfectReason> {
        match self {
            Self::NotMonitored | Self::NotApplicable | Self::Untouched => None,
            Self::Unverified => Some(NotBitPerfectReason::EndpointVolumeUnverified),
            Self::Altered => Some(NotBitPerfectReason::EndpointVolumeAltered),
        }
    }

    #[must_use]
    pub const fn for_track(self, altered_during_track: bool) -> Self {
        if altered_during_track {
            Self::Altered
        } else {
            self
        }
    }

    #[must_use]
    pub const fn is_altered(self) -> bool {
        matches!(self, Self::Altered)
    }
}
