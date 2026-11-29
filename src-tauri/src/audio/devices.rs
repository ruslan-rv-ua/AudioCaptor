use crate::audio::types::AudioDevice;
use wasapi::*;

/// The active devices of one direction: microphones for `Capture`, outputs
/// (for loopback capture) for `Render`.
fn active_devices(direction: Direction) -> anyhow::Result<DeviceCollection> {
    Ok(DeviceEnumerator::new()?.get_device_collection(direction)?)
}

/// Enumerates all active audio input devices (microphones).
pub fn list_input_devices() -> anyhow::Result<Vec<AudioDevice>> {
    let collection = active_devices(Direction::Capture)?;
    let count = collection.get_nbr_devices()?;
    let mut devices = Vec::new();

    for i in 0..count {
        let device = collection.get_device_at_index(i)?;
        let id = device.get_id()?;
        let name = device.get_friendlyname()?;
        devices.push(AudioDevice {
            id,
            name,
            is_input: true,
        });
    }

    Ok(devices)
}

/// Enumerates all active audio output devices (for loopback capture).
pub fn list_output_devices() -> anyhow::Result<Vec<AudioDevice>> {
    let collection = active_devices(Direction::Render)?;
    let count = collection.get_nbr_devices()?;
    let mut devices = Vec::new();

    for i in 0..count {
        let device = collection.get_device_at_index(i)?;
        let id = device.get_id()?;
        let name = device.get_friendlyname()?;
        devices.push(AudioDevice {
            id,
            name,
            is_input: false,
        });
    }

    Ok(devices)
}

/// Returns all audio devices (inputs + outputs).
pub fn list_all_devices() -> anyhow::Result<Vec<AudioDevice>> {
    let mut all = list_input_devices()?;
    all.extend(list_output_devices()?);
    Ok(all)
}

/// Find a device by its ID among the active devices of the given direction.
///
/// `DeviceEnumerator::get_device` is not used: it also finds a device that is
/// unplugged or disabled, or one of the other direction, and recording from
/// such a device would then fail later and with another error.
pub fn get_device_by_id(id: &str, direction: Direction) -> anyhow::Result<Device> {
    let collection = active_devices(direction)?;
    let count = collection.get_nbr_devices()?;

    for i in 0..count {
        let device = collection.get_device_at_index(i)?;
        if device.get_id()? == id {
            return Ok(device);
        }
    }

    anyhow::bail!("Device not found: {}", id)
}
