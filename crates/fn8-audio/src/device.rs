//! Microphones (capture endpoints): the list for the Settings screen and the choice of the
//! device that the capture opens. Nothing here activates an audio client, so listing never
//! opens a microphone.

use wasapi::{DeviceEnumerator, DeviceState, Direction};

use crate::capture::{AudioError, ComGuard};

/// One active capture endpoint (a microphone or a virtual input such as
/// "Sonar - Microphone").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputDevice {
    /// Endpoint ID (`IMMDevice::GetId`), for example `{0.0.1.00000000}.{guid}`. The value of
    /// `audio.microphone_device` in the config.
    pub id: String,
    /// Full Windows name (`PKEY_Device_FriendlyName`), for example
    /// `Microphone (USB Audio Device)`.
    pub name: String,
    /// True for the Windows default input device (console role).
    pub is_default: bool,
}

/// The endpoint that the microphone stream opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MicEndpoint {
    /// The Windows default input device. The stream follows a change of the default.
    Default,
    /// One endpoint by its ID. The stream stays on it.
    Device(String),
}

/// The result of [`choose_input_device`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicChoice {
    /// The endpoint to open.
    pub endpoint: MicEndpoint,
    /// True when a device was configured but is not in the list of active devices: the
    /// capture records the default device instead.
    pub missing: bool,
}

/// Chooses the microphone endpoint for the configured device ID (`None` = the default) and
/// the list of active devices.
///
/// - `None`: the default device, not missing.
/// - An ID in `devices`: that device.
/// - An ID that is not in `devices` (also an empty list): the default device, missing.
pub fn choose_input_device(configured: Option<&str>, devices: &[InputDevice]) -> MicChoice {
    match configured {
        None => MicChoice {
            endpoint: MicEndpoint::Default,
            missing: false,
        },
        Some(id) if devices.iter().any(|d| d.id == id) => MicChoice {
            endpoint: MicEndpoint::Device(id.to_owned()),
            missing: false,
        },
        Some(_) => MicChoice {
            endpoint: MicEndpoint::Default,
            missing: true,
        },
    }
}

/// The active capture endpoints (`EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)`) with
/// their friendly names, in Windows order. Activates no audio client: no microphone opens.
///
/// Joins COM on the calling thread when needed (multithreaded apartment; a thread that is
/// already in a single-threaded apartment also works).
pub fn list_input_devices() -> Result<Vec<InputDevice>, AudioError> {
    // `_com` is the first binding, so the COM objects below drop before `CoUninitialize`.
    let _com = ComGuard::join()?;
    let enumerator = DeviceEnumerator::new()?;
    enumerate_input_devices(&enumerator)
}

/// [`list_input_devices`] with an enumerator of the caller (COM is already initialized).
pub(crate) fn enumerate_input_devices(
    enumerator: &DeviceEnumerator,
) -> Result<Vec<InputDevice>, AudioError> {
    let default_id = enumerator
        .get_default_device(Direction::Capture)
        .and_then(|d| d.get_id())
        .ok();
    let collection = enumerator.get_device_collection(Direction::Capture)?;
    let count = collection.get_nbr_devices()?;
    let mut devices = Vec::with_capacity(count as usize);
    for index in 0..count {
        let device = collection.get_device_at_index(index)?;
        let id = device.get_id()?;
        let name = device.get_friendlyname().unwrap_or_else(|_| id.clone());
        devices.push(InputDevice {
            is_default: default_id.as_deref() == Some(id.as_str()),
            id,
            name,
        });
    }
    Ok(devices)
}

/// The friendly name of endpoint `id` in any state (also unplugged or disabled), or `id`
/// itself when Windows does not know it.
pub(crate) fn endpoint_name(enumerator: &DeviceEnumerator, id: &str) -> String {
    enumerator
        .get_device(id)
        .and_then(|d| d.get_friendlyname())
        .unwrap_or_else(|_| id.to_owned())
}

/// True when endpoint `id` exists and is active. Reads the state only: activates no audio
/// client.
pub fn is_endpoint_active(enumerator: &DeviceEnumerator, id: &str) -> bool {
    enumerator
        .get_device(id)
        .and_then(|d| d.get_state())
        .is_ok_and(|state| state == DeviceState::Active)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str, is_default: bool) -> InputDevice {
        InputDevice {
            id: id.into(),
            name: name.into(),
            is_default,
        }
    }

    fn sample() -> Vec<InputDevice> {
        vec![
            device(
                "{0.0.1.00000000}.{a}",
                "Microphone (USB Audio Device)",
                true,
            ),
            device(
                "{0.0.1.00000000}.{b}",
                "Sonar - Microphone (SteelSeries Sonar Virtual Audio Device)",
                false,
            ),
        ]
    }

    #[test]
    fn a_present_id_opens_that_device() {
        let choice = choose_input_device(Some("{0.0.1.00000000}.{b}"), &sample());
        assert_eq!(
            choice,
            MicChoice {
                endpoint: MicEndpoint::Device("{0.0.1.00000000}.{b}".into()),
                missing: false,
            }
        );
    }

    #[test]
    fn a_missing_id_opens_the_default_and_sets_the_flag() {
        let choice = choose_input_device(Some("{0.0.1.00000000}.{gone}"), &sample());
        assert_eq!(
            choice,
            MicChoice {
                endpoint: MicEndpoint::Default,
                missing: true,
            }
        );
    }

    #[test]
    fn no_id_opens_the_default() {
        let choice = choose_input_device(None, &sample());
        assert_eq!(
            choice,
            MicChoice {
                endpoint: MicEndpoint::Default,
                missing: false,
            }
        );
    }

    #[test]
    fn an_empty_list_opens_the_default() {
        assert_eq!(
            choose_input_device(None, &[]),
            MicChoice {
                endpoint: MicEndpoint::Default,
                missing: false,
            }
        );
        assert_eq!(
            choose_input_device(Some("{0.0.1.00000000}.{a}"), &[]),
            MicChoice {
                endpoint: MicEndpoint::Default,
                missing: true,
            }
        );
    }

    /// Lists the real capture endpoints. Activates no audio client: no stream opens.
    #[test]
    #[ignore = "live: reads the Windows capture endpoints (no stream)"]
    fn live_lists_input_devices_with_ids_names_and_at_most_one_default() {
        let devices = list_input_devices().expect("the endpoint list");
        for d in &devices {
            println!("{} | {} | default {}", d.name, d.id, d.is_default);
            assert!(!d.id.is_empty(), "{d:?}");
            assert!(!d.name.is_empty(), "{d:?}");
        }
        let defaults = devices.iter().filter(|d| d.is_default).count();
        assert!(defaults <= 1, "{defaults} default devices: {devices:?}");
        let mut ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), devices.len(), "duplicate IDs: {devices:?}");
    }
}
