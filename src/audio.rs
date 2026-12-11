//! Core Audio (WASAPI endpoint) access: volume, mute, peak meter, device list,
//! switching the default playback device, and change notifications.

use std::ffi::c_void;
use windows::core::{implement, interface, IUnknown, IUnknown_Vtbl, Interface, Result, GUID, HRESULT, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl, IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA,
    DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[allow(non_snake_case, clippy::upper_case_acronyms)]
mod policy {
    use super::*;
    /// Undocumented but long-stable interface used by every "switch audio device" tool.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, fmt: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: i32, fmt: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, a: *mut c_void, b: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn GetPropertyValue(&self, id: PCWSTR, key: *const PROPERTYKEY, v: *mut c_void) -> HRESULT;
        fn SetPropertyValue(&self, id: PCWSTR, key: *const PROPERTYKEY, v: *mut c_void) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    /// Make `id` the default endpoint for every role.
    pub fn set_default_all_roles(id: PCWSTR) -> Result<()> {
        unsafe {
            let pc: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
            for role in [eConsole, eMultimedia, eCommunications] {
                pc.SetDefaultEndpoint(id, role).ok()?;
            }
        }
        Ok(())
    }
}

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// DEVPKEY_Device_InstanceId of the parent device; contains "BTHENUM"/"BTHHFENUM" for Bluetooth.
const PKEY_DEVICE_PARENT_INSTANCE: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc), pid: 2 };

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub bluetooth: bool,
    pub is_default: bool,
    pub volume: u32,
    pub muted: bool,
}

pub struct Audio {
    pub enumerator: IMMDeviceEnumerator,
}

pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub bluetooth: bool,
    pub device: IMMDevice,
    pub volume: IAudioEndpointVolume,
    meter: std::cell::OnceCell<Option<IAudioMeterInformation>>,
}

fn device_id(d: &IMMDevice) -> String {
    unsafe {
        match d.GetId() {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            }
            Err(_) => String::new(),
        }
    }
}

fn string_prop(d: &IMMDevice, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let store = d.OpenPropertyStore(STGM_READ).ok()?;
        let v = store.GetValue(key).ok()?;
        let s = v.to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

impl Audio {
    pub fn new() -> Result<Audio> {
        let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Audio { enumerator })
    }

    pub fn default_id(&self) -> Option<String> {
        unsafe { self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().map(|d| device_id(&d)) }
    }

    pub fn default_endpoint(&self) -> Option<Endpoint> {
        let d = unsafe { self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()? };
        Endpoint::from_device(d)
    }

    pub fn endpoint(&self, id: &str) -> Option<Endpoint> {
        let w = crate::win::wide(id);
        let d = unsafe { self.enumerator.GetDevice(PCWSTR(w.as_ptr())).ok()? };
        Endpoint::from_device(d)
    }

    /// Active playback devices in system order.
    pub fn devices(&self) -> Vec<DeviceInfo> {
        let default = self.default_id();
        let mut out = Vec::new();
        unsafe {
            let Ok(col) = self.enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
                return out;
            };
            let n = col.GetCount().unwrap_or(0);
            for i in 0..n {
                if let Ok(d) = col.Item(i) {
                    if let Some(ep) = Endpoint::from_device(d) {
                        out.push(DeviceInfo {
                            is_default: Some(&ep.id) == default.as_ref(),
                            volume: ep.get_volume(),
                            muted: ep.is_muted(),
                            id: ep.id,
                            name: ep.name,
                            bluetooth: ep.bluetooth,
                        });
                    }
                }
            }
        }
        out
    }

    /// Make `id` the default device for every role (console, multimedia, communications).
    pub fn set_default(&self, id: &str) -> Result<()> {
        let w = crate::win::wide(id);
        policy::set_default_all_roles(PCWSTR(w.as_ptr()))
    }

    pub fn register(&self, client: &IMMNotificationClient) {
        unsafe {
            let _ = self.enumerator.RegisterEndpointNotificationCallback(client);
        }
    }

    pub fn unregister(&self, client: &IMMNotificationClient) {
        unsafe {
            let _ = self.enumerator.UnregisterEndpointNotificationCallback(client);
        }
    }
}

impl Endpoint {
    fn from_device(device: IMMDevice) -> Option<Endpoint> {
        let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None).ok()? };
        let id = device_id(&device);
        let name = string_prop(&device, &PKEY_Device_FriendlyName).unwrap_or_else(|| "Unknown device".into());
        let bluetooth = string_prop(&device, &PKEY_DEVICE_PARENT_INSTANCE)
            .map(|s| s.to_ascii_uppercase().contains("BTH"))
            .unwrap_or(false);
        Some(Endpoint { id, name, bluetooth, device, volume, meter: Default::default() })
    }

    pub fn get_volume_scalar(&self) -> f32 {
        unsafe { self.volume.GetMasterVolumeLevelScalar().unwrap_or(0.0) }
    }

    /// 0–100, rounded like tb-vol-scroll's "friendly volume".
    pub fn get_volume(&self) -> u32 {
        (self.get_volume_scalar() * 100.0).round().clamp(0.0, 100.0) as u32
    }

    pub fn set_volume(&self, pct: u32) {
        let v = pct.min(100) as f32 / 100.0;
        unsafe {
            let _ = self.volume.SetMasterVolumeLevelScalar(v, std::ptr::null());
        }
    }

    pub fn set_volume_scalar(&self, v: f32) {
        unsafe {
            let _ = self.volume.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
        }
    }

    pub fn is_muted(&self) -> bool {
        unsafe { self.volume.GetMute().map(|b| b.as_bool()).unwrap_or(false) }
    }

    pub fn set_mute(&self, mute: bool) {
        unsafe {
            let _ = self.volume.SetMute(BOOL::from(mute), std::ptr::null());
        }
    }

    /// Current output peak, 0..1 (before the master volume is applied).
    pub fn peak(&self) -> f32 {
        let m = self.meter.get_or_init(|| unsafe { self.device.Activate(CLSCTX_ALL, None).ok() });
        m.as_ref().and_then(|m| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0)
    }

    /// False once the endpoint object went stale (audio service restarted, device gone).
    pub fn alive(&self) -> bool {
        unsafe { self.volume.GetMasterVolumeLevelScalar().is_ok() }
    }

    pub fn register(&self, cb: &IAudioEndpointVolumeCallback) {
        unsafe {
            let _ = self.volume.RegisterControlChangeNotify(cb);
        }
    }

    pub fn unregister(&self, cb: &IAudioEndpointVolumeCallback) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(cb);
        }
    }
}

fn post(hwnd: isize, msg: u32) {
    unsafe {
        let _ = PostMessageW(HWND(hwnd as *mut c_void), msg, WPARAM(0), LPARAM(0));
    }
}

/// Posts `msg` to a window whenever the endpoint's volume or mute state changes.
#[implement(IAudioEndpointVolumeCallback)]
pub struct VolumeNotifier {
    pub hwnd: isize,
    pub msg: u32,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeNotifier_Impl {
    fn OnNotify(&self, _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        post(self.hwnd, self.msg);
        Ok(())
    }
}

/// Posts `msg` to a window whenever playback devices are added, removed or the default changes.
#[implement(IMMNotificationClient)]
pub struct DeviceNotifier {
    pub hwnd: isize,
    pub msg: u32,
}

impl IMMNotificationClient_Impl for DeviceNotifier_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        post(self.hwnd, self.msg);
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> {
        post(self.hwnd, self.msg);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> {
        post(self.hwnd, self.msg);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _role: ERole, _id: &PCWSTR) -> Result<()> {
        if flow == eRender {
            post(self.hwnd, self.msg);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

// Keep `Interface` in scope for `.cast()` users of this module.
#[allow(unused_imports)]
use Interface as _;
