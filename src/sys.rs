//! Thin wrappers over Windows services: volume, network, Bluetooth, power, keyboard and
//! foreground hooks, startup registration, clipboard, monitors and shell helpers.

use std::path::{Path, PathBuf};

use windows::core::{implement, w, Result, BOOL, GUID, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothMajorClass};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::events::{self, post, Event, WM_APP_CAPS, WM_APP_FOREGROUND, WM_APP_LANG};

use windows_core::Interface;

// ---------------------------------------------------------------- volume

/// Volume changes we make ourselves carry this context so they don't pop the HUD.
pub const OWN_VOLUME_CONTEXT: GUID = GUID::from_u128(0x5e1d_0c7a_9b3f_4c2e_a1d4_5355_4e4f_5443);

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VolumeTargetId {
    Master,
    Device(String),
    App { pid: u32, name: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolumeSourceChoice {
    pub id: VolumeTargetId,
    pub label: String,
    pub selected: bool,
    pub icon: char,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerSession {
    pub id: VolumeTargetId,
    pub name: String,
    pub level: f32,
    pub muted: bool,
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback;

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(d) = unsafe { data.as_ref() } {
            if d.guidEventContext != OWN_VOLUME_CONTEXT {
                post(Event::Volume { level: d.fMasterVolume, muted: d.bMuted.as_bool() });
            }
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceCallback;

impl IMMNotificationClient_Impl for DeviceCallback_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            post(Event::AudioDeviceChanged);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn device_name(dev: &IMMDevice) -> String {
    unsafe {
        let Ok(store) = dev.OpenPropertyStore(STGM_READ) else { return "Audio Device".into() };
        store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME)
            .ok()
            .map(|v| v.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Audio Device".into())
    }
}

fn device_icon(name: &str) -> char {
    let lower = name.to_ascii_lowercase();
    if lower.contains("headphone") || lower.contains("headset") || lower.contains("earphone") || lower.contains("airpod") {
        crate::gfx::icon::HEADPHONE
    } else if lower.contains("tv") || lower.contains("display") || lower.contains("monitor") || lower.contains("hdmi") {
        crate::gfx::icon::DISPLAY
    } else {
        crate::gfx::icon::VOLUME
    }
}

fn app_icon(name: &str) -> char {
    if name == "System Sounds" {
        crate::gfx::icon::BELL
    } else {
        crate::gfx::icon::MUSIC
    }
}

pub fn format_app_name(raw: &str) -> String {
    let stem = raw.strip_suffix(".exe").or_else(|| raw.strip_suffix(".EXE")).unwrap_or(raw);
    match stem.to_ascii_lowercase().as_str() {
        "chrome" => "Google Chrome".into(),
        "msedge" => "Microsoft Edge".into(),
        "firefox" => "Firefox".into(),
        "spotify" => "Spotify".into(),
        "discord" => "Discord".into(),
        "wavee" => "Wavee".into(),
        "stellars" => "Stellars".into(),
        "steam" => "Steam".into(),
        "vlc" => "VLC media player".into(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => raw.to_string(),
            }
        }
    }
}

pub struct Audio {
    enumerator: IMMDeviceEnumerator,
    endpoint: Option<IAudioEndpointVolume>,
    volume_cb: IAudioEndpointVolumeCallback,
    _device_cb: IMMNotificationClient,
    target: VolumeTargetId,
}

impl Audio {
    pub fn new() -> Result<Audio> {
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device_cb: IMMNotificationClient = DeviceCallback.into();
            enumerator.RegisterEndpointNotificationCallback(&device_cb)?;
            let mut audio = Audio {
                enumerator,
                endpoint: None,
                volume_cb: VolumeCallback.into(),
                _device_cb: device_cb,
                target: VolumeTargetId::Master,
            };
            audio.rebind();
            Ok(audio)
        }
    }

    pub fn rebind(&mut self) {
        unsafe {
            if let Some(old) = self.endpoint.take() {
                let _ = old.UnregisterControlChangeNotify(&self.volume_cb);
            }
            let endpoint = self
                .enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None));
            match endpoint {
                Ok(ep) => {
                    let _ = ep.RegisterControlChangeNotify(&self.volume_cb);
                    self.endpoint = Some(ep);
                }
                Err(e) => crate::log(&format!("no audio endpoint: {e}")),
            }
        }
    }

    pub fn is_master(&self) -> bool {
        matches!(self.target, VolumeTargetId::Master)
    }

    pub fn target_name(&self) -> String {
        match &self.target {
            VolumeTargetId::Master => "Master".into(),
            VolumeTargetId::Device(id) => {
                unsafe {
                    self.enumerator.GetDevice(&HSTRING::from(id.as_str()))
                        .ok()
                        .map(|d| device_name(&d))
                        .unwrap_or_else(|| "Device".into())
                }
            }
            VolumeTargetId::App { name, .. } => format_app_name(name),
        }
    }

    pub fn select_target(&mut self, target: VolumeTargetId) {
        self.target = target;
    }

    unsafe fn device_endpoint(&self, id: &str) -> Option<IAudioEndpointVolume> {
        let dev = self.enumerator.GetDevice(&HSTRING::from(id)).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }

    unsafe fn find_sessions(&self, target_pid: u32, target_name: &str) -> Vec<ISimpleAudioVolume> {
        let mut matching = Vec::new();
        let Ok(default_dev) = self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return matching;
        };
        let Ok(session_mgr) = default_dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return matching;
        };
        let Ok(enum_sessions) = session_mgr.GetSessionEnumerator() else {
            return matching;
        };
        let count = enum_sessions.GetCount().unwrap_or(0);
        let is_sys_target = target_name == "System Sounds";

        for i in 0..count {
            let Ok(control) = enum_sessions.GetSession(i) else { continue };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
            let Ok(state) = control.GetState() else { continue };
            if state == AudioSessionStateExpired { continue };

            let is_sys = control2.IsSystemSoundsSession() == S_OK;
            let pid = control2.GetProcessId().unwrap_or(0);
            let matched = if is_sys_target {
                is_sys
            } else if target_pid != 0 && pid == target_pid {
                true
            } else {
                !is_sys && process_name(pid).eq_ignore_ascii_case(target_name)
            };

            if matched {
                if let Ok(vol) = control.cast::<ISimpleAudioVolume>() {
                    matching.push(vol);
                }
            }
        }
        matching
    }

    pub fn get(&self) -> (f32, bool) {
        unsafe {
            match &self.target {
                VolumeTargetId::Master => self.get_master(),
                VolumeTargetId::Device(id) => {
                    if let Some(ep) = self.device_endpoint(id) {
                        let level = ep.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        (level, muted)
                    } else {
                        self.get_master()
                    }
                }
                VolumeTargetId::App { pid, name } => {
                    let sessions = self.find_sessions(*pid, name);
                    if let Some(first) = sessions.first() {
                        let level = first.GetMasterVolume().unwrap_or(1.0);
                        let muted = first.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        (level, muted)
                    } else {
                        self.get_master()
                    }
                }
            }
        }
    }

    fn get_master(&self) -> (f32, bool) {
        let Some(ep) = &self.endpoint else { return (0.0, true) };
        unsafe {
            let level = ep.GetMasterVolumeLevelScalar().unwrap_or(0.0);
            let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            (level, muted)
        }
    }

    pub fn set(&self, level: f32) {
        let clamped = level.clamp(0.0, 1.0);
        unsafe {
            match &self.target {
                VolumeTargetId::Master => self.set_master(clamped),
                VolumeTargetId::Device(id) => {
                    if let Some(ep) = self.device_endpoint(id) {
                        let _ = ep.SetMasterVolumeLevelScalar(clamped, &OWN_VOLUME_CONTEXT);
                        if clamped > 0.0 {
                            let _ = ep.SetMute(false, &OWN_VOLUME_CONTEXT);
                        }
                    } else {
                        self.set_master(clamped);
                    }
                }
                VolumeTargetId::App { pid, name } => {
                    let sessions = self.find_sessions(*pid, name);
                    if !sessions.is_empty() {
                        for vol in sessions {
                            let _ = vol.SetMasterVolume(clamped, &OWN_VOLUME_CONTEXT);
                            if clamped > 0.0 {
                                let _ = vol.SetMute(false, &OWN_VOLUME_CONTEXT);
                            }
                        }
                    } else {
                        self.set_master(clamped);
                    }
                }
            }
        }
    }

    fn set_master(&self, level: f32) {
        if let Some(ep) = &self.endpoint {
            unsafe {
                let _ = ep.SetMasterVolumeLevelScalar(level, &OWN_VOLUME_CONTEXT);
                if level > 0.0 {
                    let _ = ep.SetMute(false, &OWN_VOLUME_CONTEXT);
                }
            }
        }
    }

    pub fn toggle_mute(&self) {
        unsafe {
            match &self.target {
                VolumeTargetId::Master => self.toggle_mute_master(),
                VolumeTargetId::Device(id) => {
                    if let Some(ep) = self.device_endpoint(id) {
                        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        let _ = ep.SetMute(!muted, &OWN_VOLUME_CONTEXT);
                    } else {
                        self.toggle_mute_master();
                    }
                }
                VolumeTargetId::App { pid, name } => {
                    let sessions = self.find_sessions(*pid, name);
                    if let Some(first) = sessions.first() {
                        let muted = first.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        for vol in &sessions {
                            let _ = vol.SetMute(!muted, &OWN_VOLUME_CONTEXT);
                        }
                    } else {
                        self.toggle_mute_master();
                    }
                }
            }
        }
    }

    pub fn mixer_sessions(&self) -> Vec<MixerSession> {
        let mut out = Vec::new();
        let (master_lvl, master_mute) = self.get_master();
        out.push(MixerSession {
            id: VolumeTargetId::Master,
            name: "Master".into(),
            level: master_lvl,
            muted: master_mute,
        });
        unsafe {
            if let Ok(default_dev) = self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                if let Ok(mgr) = default_dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                    if let Ok(enum_sessions) = mgr.GetSessionEnumerator() {
                        let count = enum_sessions.GetCount().unwrap_or(0);
                        let mut seen = std::collections::HashSet::new();
                        for i in 0..count {
                            let Ok(control) = enum_sessions.GetSession(i) else { continue };
                            let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                            let Ok(state) = control.GetState() else { continue };
                            if state == AudioSessionStateExpired { continue; }
                            let is_sys = control2.IsSystemSoundsSession() == S_OK;
                            let pid = control2.GetProcessId().unwrap_or(0);
                            let raw_name = if is_sys { "System Sounds".to_string() } else { process_name(pid) };
                            if raw_name.is_empty() { continue; }
                            let display = if is_sys { raw_name.clone() } else { format_app_name(&raw_name) };
                            if !seen.insert(display.to_ascii_lowercase()) { continue; }
                            let Ok(vol) = control.cast::<ISimpleAudioVolume>() else { continue };
                            let level = vol.GetMasterVolume().unwrap_or(1.0);
                            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                            out.push(MixerSession {
                                id: VolumeTargetId::App { pid, name: raw_name },
                                name: display,
                                level,
                                muted,
                            });
                            if out.len() >= 7 {
                                break;
                            }
                        }
                    }
                }
            }
        }
        out
    }

    pub fn set_target_volume(&self, target: &VolumeTargetId, level: f32) {
        let clamped = level.clamp(0.0, 1.0);
        unsafe {
            match target {
                VolumeTargetId::Master => self.set_master(clamped),
                VolumeTargetId::Device(id) => {
                    if let Some(ep) = self.device_endpoint(id) {
                        let _ = ep.SetMasterVolumeLevelScalar(clamped, &OWN_VOLUME_CONTEXT);
                        if clamped > 0.0 {
                            let _ = ep.SetMute(false, &OWN_VOLUME_CONTEXT);
                        }
                    }
                }
                VolumeTargetId::App { pid, name } => {
                    for vol in self.find_sessions(*pid, name) {
                        let _ = vol.SetMasterVolume(clamped, &OWN_VOLUME_CONTEXT);
                        if clamped > 0.0 {
                            let _ = vol.SetMute(false, &OWN_VOLUME_CONTEXT);
                        }
                    }
                }
            }
        }
    }

    pub fn toggle_target_mute(&self, target: &VolumeTargetId) {
        unsafe {
            match target {
                VolumeTargetId::Master => self.toggle_mute_master(),
                VolumeTargetId::Device(id) => {
                    if let Some(ep) = self.device_endpoint(id) {
                        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        let _ = ep.SetMute(!muted, &OWN_VOLUME_CONTEXT);
                    }
                }
                VolumeTargetId::App { pid, name } => {
                    let sessions = self.find_sessions(*pid, name);
                    if let Some(first) = sessions.first() {
                        let muted = first.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        for vol in &sessions {
                            let _ = vol.SetMute(!muted, &OWN_VOLUME_CONTEXT);
                        }
                    }
                }
            }
        }
    }

    fn toggle_mute_master(&self) {
        if let Some(ep) = &self.endpoint {
            let (_, muted) = self.get_master();
            unsafe {
                let _ = ep.SetMute(!muted, &OWN_VOLUME_CONTEXT);
            }
        }
    }

    pub fn source_choices(&self) -> Vec<VolumeSourceChoice> {
        let mut choices = Vec::new();
        unsafe {
            let default_id = self.enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()
                .and_then(|d| d.GetId().ok().and_then(|s| s.to_string().ok()))
                .unwrap_or_default();

            // 1. Playback devices
            let mut dev_choices = Vec::new();
            if let Ok(collection) = self.enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                let dev_count = collection.GetCount().unwrap_or(0);
                for i in 0..dev_count {
                    let Ok(dev) = collection.Item(i) else { continue };
                    let id = dev.GetId().ok().and_then(|s| s.to_string().ok()).unwrap_or_default();
                    if id.is_empty() { continue };
                    let raw_name = device_name(&dev);
                    let is_default = id == default_id;
                    let icon = device_icon(&raw_name);
                    let (target_id, label, selected) = if is_default {
                        let selected = matches!(self.target, VolumeTargetId::Master)
                            || matches!(&self.target, VolumeTargetId::Device(dev_id) if dev_id == &id);
                        (VolumeTargetId::Master, format!("{raw_name} (Default)"), selected)
                    } else {
                        let selected = matches!(&self.target, VolumeTargetId::Device(dev_id) if dev_id == &id);
                        (VolumeTargetId::Device(id.clone()), raw_name, selected)
                    };
                    dev_choices.push(VolumeSourceChoice {
                        id: target_id,
                        label,
                        selected,
                        icon,
                    });
                }
            }
            dev_choices.sort_by_key(|c| if c.id == VolumeTargetId::Master { 0 } else { 1 });
            choices.extend(dev_choices);

            // 2. Applications (Audio sessions on default endpoint)
            if let Ok(default_dev) = self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                if let Ok(mgr) = default_dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                    if let Ok(enum_sessions) = mgr.GetSessionEnumerator() {
                        let count = enum_sessions.GetCount().unwrap_or(0);
                        let mut seen = std::collections::HashSet::new();

                        for i in 0..count {
                            let Ok(control) = enum_sessions.GetSession(i) else { continue };
                            let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                            let Ok(state) = control.GetState() else { continue };
                            if state == AudioSessionStateExpired { continue };

                            let is_sys = control2.IsSystemSoundsSession() == S_OK;
                            let pid = control2.GetProcessId().unwrap_or(0);
                            let (app_id, display_label, icon) = if is_sys {
                                (
                                    VolumeTargetId::App { pid: 0, name: "System Sounds".into() },
                                    "System Sounds".to_string(),
                                    app_icon("System Sounds"),
                                )
                            } else {
                                if pid == 0 { continue };
                                let proc = process_name(pid);
                                if proc == "unknown" || proc.is_empty() { continue };
                                let display = control.GetDisplayName().ok().and_then(|s| s.to_string().ok()).unwrap_or_default();
                                let clean_display = if !display.is_empty() && !display.starts_with('@') {
                                    display
                                } else {
                                    format_app_name(&proc)
                                };
                                let icon = app_icon(&clean_display);
                                (
                                    VolumeTargetId::App { pid, name: proc },
                                    clean_display,
                                    icon,
                                )
                            };

                            if seen.insert(display_label.clone()) {
                                let selected = match &self.target {
                                    VolumeTargetId::App { pid: t_pid, name: t_name } => {
                                        match &app_id {
                                            VolumeTargetId::App { pid: a_pid, name: a_name } => {
                                                (*t_pid != 0 && t_pid == a_pid) || t_name.eq_ignore_ascii_case(a_name)
                                            }
                                            _ => false,
                                        }
                                    }
                                    _ => false,
                                };
                                choices.push(VolumeSourceChoice {
                                    id: app_id,
                                    label: display_label,
                                    selected,
                                    icon,
                                });
                            }
                        }
                    }
                }
            }
        }
        choices
    }
}

// ---------------------------------------------------------------- network

pub fn network_state() -> (bool, String) {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else { return (false, String::new()) };
    let connected =
        profile.GetNetworkConnectivityLevel().map(|l| l == NetworkConnectivityLevel::InternetAccess).unwrap_or(false);
    let name = if profile.IsWlanConnectionProfile().unwrap_or(false) {
        profile.WlanConnectionProfileDetails().and_then(|d| d.GetConnectedSsid()).map(|s| s.to_string()).unwrap_or_default()
    } else {
        profile.ProfileName().map(|s| s.to_string()).unwrap_or_default()
    };
    (connected, name)
}

pub fn start_network_watch() {
    let handler = NetworkStatusChangedEventHandler::new(|_| {
        let (connected, name) = network_state();
        post(Event::Network { connected, name });
        Ok(())
    });
    if let Err(e) = NetworkInformation::NetworkStatusChanged(&handler) {
        crate::log(&format!("network watch unavailable: {e}"));
    }
}

// ---------------------------------------------------------------- bluetooth audio

pub fn start_bluetooth_watch() {
    std::thread::spawn(|| {
        if let Err(e) = bluetooth_watch() {
            crate::log(&format!("bluetooth watch unavailable: {e}"));
        }
    });
}

fn is_audio_device(id: &HSTRING) -> bool {
    BluetoothDevice::FromIdAsync(id)
        .and_then(|op| op.get())
        .and_then(|d| d.ClassOfDevice())
        .and_then(|c| c.MajorClass())
        .map(|m| m == BluetoothMajorClass::AudioVideo)
        .unwrap_or(false)
}

fn bluetooth_watch() -> Result<()> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    let selector = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?;
    let watcher = DeviceInformation::CreateWatcherAqsFilter(&selector)?;
    let known: Arc<Mutex<HashMap<String, String>>> = Arc::default();
    let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let (k, r) = (known.clone(), ready.clone());
    watcher.Added(&TypedEventHandler::new(move |_, info: windows::core::Ref<DeviceInformation>| {
        let Some(info) = info.as_ref() else { return Ok(()) };
        let id = info.Id()?;
        if !is_audio_device(&id) {
            return Ok(());
        }
        let name = info.Name()?.to_string();
        k.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), name.clone());
        if r.load(std::sync::atomic::Ordering::SeqCst) {
            post(Event::Bluetooth { name, connected: true });
        }
        Ok(())
    }))?;
    let k = known.clone();
    watcher.Removed(&TypedEventHandler::new(move |_, upd: windows::core::Ref<windows::Devices::Enumeration::DeviceInformationUpdate>| {
        let Some(upd) = upd.as_ref() else { return Ok(()) };
        if let Some(name) = k.lock().unwrap_or_else(|e| e.into_inner()).remove(&upd.Id()?.to_string()) {
            post(Event::Bluetooth { name, connected: false });
        }
        Ok(())
    }))?;
    watcher.Updated(&TypedEventHandler::new(|_, _| Ok(())))?;
    let r = ready.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
        r.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }))?;
    watcher.Start()?;
    // The watcher lives as long as the app; park this thread to keep it referenced.
    loop {
        std::thread::park();
        let _ = &watcher;
    }
}

// ---------------------------------------------------------------- power

pub const GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS: GUID = GUID::from_u128(0x8ffee2c6_2d01_46be_adb9_398addc5b4ff);
pub const GUID_ACDC_SOURCE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
pub const GUID_BATTERY_PERCENT: GUID = GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);

pub fn register_power(hwnd: HWND) {
    for guid in [GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS, GUID_ACDC_SOURCE, GUID_BATTERY_PERCENT] {
        unsafe {
            let _ = RegisterPowerSettingNotification(HANDLE(hwnd.0), &guid, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
    }
}

/// (percent, charging, has battery)
pub fn battery() -> (u8, bool, bool) {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return (100, false, false);
    }
    let has = s.BatteryFlag != 128 && s.BatteryFlag != 255;
    (s.BatteryLifePercent.min(100), s.ACLineStatus == 1, has)
}

// ---------------------------------------------------------------- system monitor & bluetooth battery

#[derive(Clone, Debug, Default)]
pub struct SysMetrics {
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_free_gb: f32,
    pub disk_total_gb: f32,
    pub uptime_s: u64,
    pub battery: (u8, bool, bool),
}

fn filetime_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

static DISK_CACHE: std::sync::Mutex<(Option<std::time::Instant>, f32, f32)> =
    std::sync::Mutex::new((None, 0.0, 0.0));

pub fn system_metrics(prev_cpu: &mut Option<(u64, u64)>) -> SysMetrics {
    let mut m = SysMetrics::default();
    unsafe {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            let i = filetime_u64(idle);
            let total = filetime_u64(kernel).saturating_add(filetime_u64(user));
            if let Some((pi, pt)) = *prev_cpu {
                let di = i.saturating_sub(pi);
                let dt = total.saturating_sub(pt);
                if dt > 0 {
                    m.cpu_pct = ((dt.saturating_sub(di)) as f32 / dt as f32 * 100.0).clamp(0.0, 100.0);
                }
            }
            *prev_cpu = Some((i, total));
        }
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
            let total = mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let avail = mem.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            m.ram_total_gb = total as f32;
            m.ram_used_gb = (total - avail).max(0.0) as f32;
            m.ram_pct = mem.dwMemoryLoad as f32;
        }
        let mut disk = DISK_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if disk.0.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(15)) {
            let mut free_avail = 0u64;
            let mut total_bytes = 0u64;
            if GetDiskFreeSpaceExW(w!("C:\\"), Some(&mut free_avail), Some(&mut total_bytes), None).is_ok() && total_bytes > 0 {
                disk.1 = (free_avail as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
                disk.2 = (total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
            }
            disk.0 = Some(std::time::Instant::now());
        }
        m.disk_free_gb = disk.1;
        m.disk_total_gb = disk.2;
        m.uptime_s = GetTickCount64() / 1000;
        m.battery = battery();
    }
    m
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtDevice {
    pub name: String,
    pub battery: Option<u8>,
    pub audio: bool,
}

static BT_DEVICES_CACHE: std::sync::Mutex<(Option<std::time::Instant>, bool, Vec<BtDevice>)> =
    std::sync::Mutex::new((None, false, Vec::new()));

/// Returns cached connected Bluetooth devices and refreshes asynchronously in the background when stale.
pub fn bluetooth_devices() -> Vec<BtDevice> {
    let mut guard = BT_DEVICES_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = guard.0.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(12));
    if stale && !guard.1 {
        guard.1 = true;
        std::thread::spawn(|| {
            let list = query_bluetooth_devices();
            let mut g = BT_DEVICES_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            g.0 = Some(std::time::Instant::now());
            g.1 = false;
            g.2 = list;
        });
    }
    guard.2.clone()
}

fn query_bluetooth_devices() -> Vec<BtDevice> {
    let mut out = Vec::new();
    let Ok(selector) = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected) else {
        return out;
    };
    let Ok(list) = DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.get()) else {
        return out;
    };
    let count = list.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(info) = list.GetAt(i) else { continue };
        let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
        if name.trim().is_empty() { continue; }
        let battery = info.Properties().ok()
            .and_then(|p| p.Lookup(&HSTRING::from("System.Devices.Aep.Bluetooth.Le.Battery")).ok())
            .and_then(|v| v.cast::<windows::Foundation::IPropertyValue>().ok())
            .and_then(|pv| pv.GetUInt8().ok().or_else(|| pv.GetInt32().ok().map(|n| n.clamp(0, 100) as u8)));
        let audio = info.Id().ok()
            .and_then(|id| BluetoothDevice::FromIdAsync(&id).ok()?.get().ok())
            .and_then(|d| d.ClassOfDevice().ok()?.MajorClass().ok())
            .is_some_and(|m| m == BluetoothMajorClass::AudioVideo);
        if !out.iter().any(|d: &BtDevice| d.name == name) {
            out.push(BtDevice { name, battery, audio });
        }
    }
    out
}

// ---------------------------------------------------------------- hooks

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && (wparam.0 as u32 == WM_KEYUP || wparam.0 as u32 == WM_SYSKEYUP) {
        // Only the virtual-key code is read, and only to recognise these keys.
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = VIRTUAL_KEY(kb.vkCode as u16);
        let down = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
        if vk == VK_CAPITAL {
            events::wake(WM_APP_CAPS);
        } else if (vk == VK_SPACE && (down(VK_LWIN) || down(VK_RWIN)))
            || (matches!(vk, VK_LWIN | VK_RWIN) && down(VK_SPACE))
            || (matches!(vk, VK_LSHIFT | VK_RSHIFT) && (down(VK_MENU) || down(VK_CONTROL)))
            || (matches!(vk, VK_LMENU | VK_RMENU | VK_LCONTROL | VK_RCONTROL) && down(VK_SHIFT))
        {
            events::wake(WM_APP_LANG);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn win_event_proc(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, _: i32, _: u32, _: u32) {
    const OBJID_WINDOW: i32 = 0;
    if event == EVENT_SYSTEM_FOREGROUND || (id_object == OBJID_WINDOW && hwnd == GetForegroundWindow()) {
        events::wake(WM_APP_FOREGROUND);
    }
}

pub fn install_hooks() {
    unsafe {
        if let Err(e) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0) {
            crate::log(&format!("keyboard hook unavailable: {e}"));
        }
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(win_event_proc), 0, 0, flags);
        SetWinEventHook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND, None, Some(win_event_proc), 0, 0, flags);
    }
}

pub fn caps_lock_on() -> bool {
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 == 1 }
}

/// Short language tag ("ENG", "FRA", ...) of the keyboard layout in the foreground window.
pub fn keyboard_language() -> String {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let hkl = GetKeyboardLayout(thread);
        let lcid = (hkl.0 as usize & 0xffff) as u32;
        let mut name = [0u16; 85];
        if LCIDToLocaleName(lcid, Some(&mut name), 0) == 0 {
            return String::new();
        }
        let mut abbr = [0u16; 16];
        let n = GetLocaleInfoEx(PCWSTR(name.as_ptr()), LOCALE_SABBREVLANGNAME, Some(&mut abbr));
        if n <= 1 {
            return String::new();
        }
        String::from_utf16_lossy(&abbr[..n as usize - 1]).to_uppercase()
    }
}

pub fn language_display_name() -> String {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let lcid = (GetKeyboardLayout(thread).0 as usize & 0xffff) as u32;
        let mut name = [0u16; 85];
        if LCIDToLocaleName(lcid, Some(&mut name), 0) == 0 {
            return String::new();
        }
        let mut full = [0u16; 128];
        let n = GetLocaleInfoEx(PCWSTR(name.as_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut full));
        if n <= 1 {
            return String::new();
        }
        String::from_utf16_lossy(&full[..n as usize - 1])
    }
}

/// True when the foreground app covers the whole monitor (games, videos, slideshows).
pub fn foreground_is_fullscreen(monitor: &RECT) -> bool {
    check_fullscreen_blocker(monitor, false).is_some()
}

/// A window may miss covering the screen by this many pixels and still count as full screen.
const COVER_SLACK_PX: i32 = 2;
/// Windows that are never a game or video, even when they span the whole screen.
const SHELL_CLASSES: [&str; 9] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "SuiNotchWindow",
];

/// What makes the notch step aside on `monitor`, in words, or None when nothing does. Besides Windows'
/// own full-screen and presentation state, it looks at the topmost window that covers the monitor: a
/// borderless one is a game or video filling the screen, whether or not it has focus, while a
/// window with a title bar is just a maximised one.
pub fn fullscreen_blocker(monitor: &RECT) -> Option<String> {
    check_fullscreen_blocker(monitor, true)
}

fn check_fullscreen_blocker(monitor: &RECT, need_name: bool) -> Option<String> {
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(s) if s == QUNS_PRESENTATION_MODE => return Some("Windows is in presentation mode".to_string()),
            Ok(s) if (s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_BUSY) && foreground_on(monitor) => {
                return Some("Windows reports a full-screen app in front".to_string());
            }
            _ => {}
        }
    }
    let mut scan = CoverScan { monitor: *monitor, need_name, found: None };
    unsafe {
        let _ = EnumWindows(Some(scan_window), LPARAM(&mut scan as *mut _ as isize));
    }
    scan.found.filter(|w| w.borderless).map(|w| if need_name { format!("{} ({}) fills the screen", w.exe, w.class) } else { String::new() })
}

/// Whether the active window sits (by its centre) on this monitor.
fn foreground_on(monitor: &RECT) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        let mut r = RECT::default();
        if fg.0.is_null() || GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        cx >= monitor.left && cx < monitor.right && cy >= monitor.top && cy < monitor.bottom
    }
}

struct Covering {
    exe: String,
    class: String,
    borderless: bool,
}

struct CoverScan {
    monitor: RECT,
    need_name: bool,
    found: Option<Covering>,
}

/// Visits windows top to bottom and stops at the first that covers the monitor and is a real window.
unsafe extern "system" fn scan_window(hwnd: HWND, data: LPARAM) -> BOOL {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let scan = &mut *(data.0 as *mut CoverScan);
    let m = scan.monitor;
    let mut r = RECT::default();
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || GetWindowRect(hwnd, &mut r).is_err() {
        return true.into();
    }
    let covers = r.left <= m.left + COVER_SLACK_PX && r.top <= m.top + COVER_SLACK_PX && r.right >= m.right - COVER_SLACK_PX && r.bottom >= m.bottom - COVER_SLACK_PX;
    if !covers {
        return true.into();
    }
    // Overlays (Discord, Steam, recorders) are click-through or never take focus; tool windows aren't apps.
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0 {
        return true.into();
    }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
    if cloaked != 0 {
        return true.into();
    }
    let mut buf = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut buf);
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    if SHELL_CLASSES.contains(&class.as_str()) {
        return true.into();
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == windows::Win32::System::Threading::GetCurrentProcessId() {
        return true.into();
    }
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    // A maximised app with its own title bar (Electron and the like) has no system caption either,
    // but it is resizable; games and videos filling the screen are not.
    let maximised_app = IsZoomed(hwnd).as_bool() && style & WS_THICKFRAME.0 != 0;
    let borderless = style & WS_CAPTION.0 != WS_CAPTION.0 && !maximised_app;
    let exe = if borderless && scan.need_name { process_name(pid) } else { String::new() };
    scan.found = Some(Covering { exe, class, borderless });
    false.into()
}

/// File name of a process's program, or "unknown" when it can't be read.
fn process_name(pid: u32) -> String {
    use windows::core::PWSTR;
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return "unknown".to_string() };
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(handle);
        if !ok {
            return "unknown".to_string();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().unwrap_or("unknown").to_string()
    }
}

pub fn idle_seconds() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            return windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(info.dwTime) / 1000;
        }
    }
    0
}

// ---------------------------------------------------------------- startup

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("SuiNotch");

/// Windows' accent colour as 0xRRGGBB, cached; 0 means it couldn't be read.
static SYSTEM_ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn system_accent() -> Option<u32> {
    match SYSTEM_ACCENT.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        rgb => Some(rgb & 0xFF_FFFF),
    }
}

/// Re-reads the accent colour set in Windows; returns true when it changed.
pub fn refresh_system_accent() -> bool {
    let mut abgr = 0u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut abgr as *mut u32 as *mut std::ffi::c_void),
            Some(&mut size),
        )
    };
    // The value is stored as 0xAABBGGRR; the top bit keeps "read" distinct from "unknown" (0).
    let rgb = if read.is_ok() { 0x0100_0000 | ((abgr & 0xFF) << 16) | (abgr & 0xFF00) | ((abgr >> 16) & 0xFF) } else { 0 };
    SYSTEM_ACCENT.swap(rgb, std::sync::atomic::Ordering::Relaxed) != rgb
}

pub fn set_startup(enabled: bool) {
    unsafe {
        if enabled {
            let Ok(exe) = std::env::current_exe() else { return };
            let value: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
            let err = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                REG_SZ.0,
                Some(value.as_ptr() as *const _),
                (value.len() * 2) as u32,
            );
            if err != ERROR_SUCCESS {
                crate::log(&format!("cannot enable start with Windows: {err:?}"));
            }
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE);
        }
    }
}

// ---------------------------------------------------------------- clipboard

pub fn copy_text(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = (|| -> Result<()> {
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let ptr = GlobalLock(mem) as *mut u16;
            if ptr.is_null() {
                let _ = GlobalFree(Some(mem));
                return Err(windows::core::Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(mem);
            if let Err(e) = SetClipboardData(13 /* CF_UNICODETEXT */, Some(HANDLE(mem.0))) {
                let _ = GlobalFree(Some(mem));
                return Err(e);
            }
            Ok(())
        })()
        .is_ok();
        let _ = CloseClipboard();
        ok
    }
}

// ---------------------------------------------------------------- monitors

#[derive(Clone, Debug)]
pub struct Monitor {
    pub device: String,
    pub rect: RECT,
    pub work_rect: RECT,
    /// Top edge the notch hangs from: below a taskbar docked at the top, else the screen edge.
    pub top: i32,
    pub primary: bool,
    pub scale: f32,
}

unsafe extern "system" fn monitor_enum(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<Monitor>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
        let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        list.push(Monitor {
            device: String::from_utf16_lossy(&info.szDevice[..len]),
            rect: info.monitorInfo.rcMonitor,
            work_rect: info.monitorInfo.rcWork,
            top: info.monitorInfo.rcWork.top.max(info.monitorInfo.rcMonitor.top),
            primary: info.monitorInfo.dwFlags & 1 == 1,
            scale: dx as f32 / 96.0,
        });
    }
    true.into()
}

pub fn monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(monitor_enum), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|m| (!m.primary, m.rect.left));
    list
}

/// Device name of the monitor holding the active window; None for the desktop, the taskbar,
/// SuiNotch's own windows, or nothing at all.
pub fn foreground_monitor() -> Option<String> {
    use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONULL};
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == GetDesktopWindow() || fg == GetShellWindow() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == windows::Win32::System::Threading::GetCurrentProcessId() {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, &mut class);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return None;
        }
        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
        if hmon.is_invalid() {
            return None;
        }
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(hmon, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
            return None;
        }
        let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
        Some(String::from_utf16_lossy(&info.szDevice[..len]))
    }
}

/// Device name of the monitor under the mouse pointer.
pub fn cursor_monitor() -> Option<String> {
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONULL);
        if hmon.is_invalid() {
            return None;
        }
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(hmon, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
            return None;
        }
        let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
        Some(String::from_utf16_lossy(&info.szDevice[..len]))
    }
}

pub fn pick_monitor(device: Option<&str>) -> Option<Monitor> {
    let all = monitors();
    device
        .and_then(|d| all.iter().find(|m| m.device == d).cloned())
        .or_else(|| all.iter().find(|m| m.primary).cloned())
        .or_else(|| all.first().cloned())
}

// ---------------------------------------------------------------- shell

pub fn open(path: &Path) {
    let p = HSTRING::from(path.as_os_str());
    unsafe {
        ShellExecuteW(None, w!("open"), &p, None, None, SW_SHOWNORMAL);
    }
}

pub fn open_url(url: &str) {
    let p = HSTRING::from(url);
    unsafe {
        ShellExecuteW(None, w!("open"), &p, None, None, SW_SHOWNORMAL);
    }
}

pub fn file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len())
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// Files and text carried by a drag or the clipboard.
pub fn paths_from_hdrop(hdrop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        (0..count)
            .filter_map(|i| {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                (len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
            })
            .collect()
    }
}

// ---------------------------------------------------------------- time formatting

fn systemtime(dt: &chrono::DateTime<chrono::Local>) -> SYSTEMTIME {
    use chrono::{Datelike, Timelike};
    SYSTEMTIME {
        wYear: dt.year() as u16,
        wMonth: dt.month() as u16,
        wDayOfWeek: dt.weekday().num_days_from_sunday() as u16,
        wDay: dt.day() as u16,
        wHour: dt.hour() as u16,
        wMinute: dt.minute() as u16,
        wSecond: dt.second() as u16,
        wMilliseconds: 0,
    }
}

/// Time of day in the user's Windows format, or forced to 12/24 hours.
pub fn format_time(dt: &chrono::DateTime<chrono::Local>, clock: usize) -> String {
    match clock {
        1 => return dt.format("%-I:%M %p").to_string(),
        2 => return dt.format("%H:%M").to_string(),
        _ => {}
    }
    let st = systemtime(dt);
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut buf)) };
    if n > 1 {
        String::from_utf16_lossy(&buf[..n as usize - 1])
    } else {
        dt.format("%H:%M").to_string()
    }
}

pub fn month_name(year: i32, month: u32) -> String {
    let st = SYSTEMTIME { wYear: year as u16, wMonth: month as u16, wDay: 1, ..Default::default() };
    let mut buf = [0u16; 64];
    let n = unsafe {
        GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&st), w!("MMMM yyyy"), Some(&mut buf), PCWSTR::null())
    };
    if n > 1 {
        String::from_utf16_lossy(&buf[..n as usize - 1])
    } else {
        format!("{month}/{year}")
    }
}

const SHOW_SETTINGS_EVENT: PCWSTR = w!(r"Local\SuiNotch.ShowSettings");

pub fn single_instance() -> bool {
    unsafe {
        let _ = windows::Win32::System::Threading::CreateMutexW(None, true, w!(r"Local\SuiNotch.SingleInstance"));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// Second launch: grant the running copy the foreground and ask it to show Settings.
pub fn signal_running_instance() {
    use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, SHOW_SETTINGS_EVENT) {
            let _ = SetEvent(ev);
            let _ = CloseHandle(ev);
        }
    }
}

/// Running copy: waits for later launches and opens Settings when one arrives.
pub fn listen_for_second_launch() {
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    let Ok(ev) = (unsafe { CreateEventW(None, false, false, SHOW_SETTINGS_EVENT) }) else { return };
    let raw = ev.0 as isize;
    std::thread::spawn(move || loop {
        let ev = HANDLE(raw as *mut _);
        if unsafe { WaitForSingleObject(ev, INFINITE) } != WAIT_OBJECT_0 {
            return;
        }
        events::wake(events::WM_APP_SHOW_SETTINGS);
    });
}

#[cfg(test)]
mod tests {
    use super::human_size;
    use super::*;

    #[test]
    fn readable_sizes() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2_516_582), "2.4 MB");
    }

    #[test]
    fn app_name_formatting_and_icons() {
        assert_eq!(format_app_name("chrome.exe"), "Google Chrome");
        assert_eq!(format_app_name("spotify.exe"), "Spotify");
        assert_eq!(format_app_name("discord.exe"), "Discord");
        assert_eq!(format_app_name("stellars.exe"), "Stellars");
        assert_eq!(format_app_name("unknown"), "Unknown");

        assert_eq!(device_icon("Headphones (Realtek)"), crate::gfx::icon::HEADPHONE);
        assert_eq!(device_icon("AirPods Pro"), crate::gfx::icon::HEADPHONE);
        assert_eq!(device_icon("LG TV HDMI"), crate::gfx::icon::DISPLAY);
        assert_eq!(device_icon("Speakers (High Definition)"), crate::gfx::icon::VOLUME);

        assert_eq!(app_icon("System Sounds"), crate::gfx::icon::BELL);
        assert_eq!(app_icon("Spotify"), crate::gfx::icon::MUSIC);
    }

    #[test]
    fn volume_target_selection_and_choices() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if let Ok(mut audio) = Audio::new() {
            assert!(audio.is_master());
            assert_eq!(audio.target_name(), "Master");

            let choices = audio.source_choices();
            assert!(!choices.is_empty());
            assert!(choices[0].selected);
            assert_eq!(choices[0].id, VolumeTargetId::Master);

            if let Some(app_choice) = choices.iter().find(|c| matches!(c.id, VolumeTargetId::App { .. })) {
                audio.select_target(app_choice.id.clone());
                assert!(!audio.is_master());
                assert_eq!(audio.target_name(), app_choice.label);

                let updated_choices = audio.source_choices();
                assert!(!updated_choices[0].selected);
                assert!(updated_choices.iter().find(|c| c.id == app_choice.id).unwrap().selected);
            }

            audio.select_target(VolumeTargetId::Master);
            assert!(audio.is_master());
        }
    }
}
