//! Keep all COM setup and teardown on the MTA UI thread. Notifications only
//! enqueue a Windows message. The current endpoint is queried on that thread.
use crate::{WM_AUDIO, WM_DEVICE};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{HWND, PROPERTYKEY},
        Media::Audio::{Endpoints::*, *},
        System::Com::{
            CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ,
            StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
        },
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::{PCWSTR, Result, implement},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Empty when Windows does not report a name for the device.
    pub name: String,
    pub level: u8,
    pub muted: bool,
}

#[implement(IAudioEndpointVolumeCallback)]
struct Change(isize);
impl IAudioEndpointVolumeCallback_Impl for Change_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        notify(self.0, WM_AUDIO);
        Ok(())
    }
}

fn notify(hwnd: isize, message: u32) {
    // A notification may race the end of the UI thread.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as _)),
            message,
            Default::default(),
            Default::default(),
        );
    }
}

#[implement(IMMNotificationClient)]
struct Switch(isize);
impl IMMNotificationClient_Impl for Switch_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            notify(self.0, WM_DEVICE);
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn friendly_name(device: &IMMDevice) -> Result<String> {
    unsafe {
        let mut prop = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        let result = PropVariantToStringAlloc(&prop);
        let _ = PropVariantClear(&mut prop);
        let name = result?;
        let text = name.to_string().unwrap_or_default();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(text)
    }
}

pub struct Audio {
    enumerator: IMMDeviceEnumerator,
    switch: IMMNotificationClient,
    change: IAudioEndpointVolumeCallback,
    endpoint: IAudioEndpointVolume,
    name: String,
}

impl Audio {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let switch: IMMNotificationClient = Switch(hwnd.0 as isize).into();
            let change: IAudioEndpointVolumeCallback = Change(hwnd.0 as isize).into();
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let name = friendly_name(&device).unwrap_or_default();
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            enumerator.RegisterEndpointNotificationCallback(&switch)?;
            if let Err(err) = endpoint.RegisterControlChangeNotify(&change) {
                let _ = enumerator.UnregisterEndpointNotificationCallback(&switch);
                return Err(err);
            }
            Ok(Self {
                enumerator,
                switch,
                change,
                endpoint,
                name,
            })
        }
    }

    pub fn read(&self) -> Result<Volume> {
        unsafe {
            Ok(Volume {
                name: self.name.clone(),
                level: (self.endpoint.GetMasterVolumeLevelScalar()?.clamp(0., 1.) * 100.).round()
                    as u8,
                muted: self.endpoint.GetMute()?.as_bool(),
            })
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        unsafe {
            let _ = self.endpoint.UnregisterControlChangeNotify(&self.change);
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.switch);
        }
    }
}
