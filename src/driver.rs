//! Finds TI calculators in Windows' device list and binds Microsoft's inbox WinUSB driver to them.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn from_wide(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub instance_id: String,
    pub name: String,
    pub service: String,
    pub problem: u32,
}

impl Port {
    pub fn is_winusb(&self) -> bool {
        self.service.eq_ignore_ascii_case("WinUSB")
    }
}

/// Every TI-84 Plus CE family device Windows currently sees, whatever driver it has (or lacks).
pub fn ti_ports() -> Vec<Port> {
    let mut found = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(null(), wide("USB").as_ptr(), null_mut(), DIGCF_ALLCLASSES | DIGCF_PRESENT);
        if set == INVALID_HANDLE_VALUE as HDEVINFO {
            return found;
        }
        let mut i = 0;
        loop {
            let mut dev: SP_DEVINFO_DATA = zeroed();
            dev.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, i, &mut dev) == 0 {
                break;
            }
            i += 1;
            let mut id = [0u16; 512];
            if SetupDiGetDeviceInstanceIdW(set, &dev, id.as_mut_ptr(), id.len() as u32, null_mut()) == 0 {
                continue;
            }
            let id = from_wide(&id);
            if !id.to_ascii_uppercase().starts_with("USB\\VID_0451&PID_E008") {
                continue;
            }
            let prop = |p: u32| {
                let mut buf = [0u16; 256];
                let ok = SetupDiGetDeviceRegistryPropertyW(set, &dev, p, null_mut(), buf.as_mut_ptr() as *mut u8, (buf.len() * 2) as u32, null_mut());
                if ok != 0 { from_wide(&buf) } else { String::new() }
            };
            let (mut status, mut problem) = (0u32, 0u32);
            CM_Get_DevNode_Status(&mut status, &mut problem, dev.DevInst, 0);
            let name = [prop(SPDRP_FRIENDLYNAME), prop(SPDRP_DEVICEDESC)].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            found.push(Port { instance_id: id, name, service: prop(SPDRP_SERVICE), problem });
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    found
}

/// Installs the inbox "WinUsb Device" driver (winusb.inf, signed by Microsoft) on one device.
/// Needs administrator rights. Returns whether Windows asks for a restart.
pub fn bind_winusb(instance_id: &str) -> Result<bool, String> {
    let last = |what: &str| format!("{what} failed (Windows error {})", unsafe { GetLastError() });
    unsafe {
        let set = SetupDiCreateDeviceInfoList(null(), null_mut());
        if set == INVALID_HANDLE_VALUE as HDEVINFO {
            return Err(last("Opening the device list"));
        }
        let result = (|| {
            let mut dev: SP_DEVINFO_DATA = zeroed();
            dev.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiOpenDeviceInfoW(set, wide(instance_id).as_ptr(), null_mut(), 0, &mut dev) == 0 {
                return Err(last("Finding the calculator"));
            }
            let mut params: SP_DEVINSTALL_PARAMS_W = zeroed();
            params.cbSize = size_of::<SP_DEVINSTALL_PARAMS_W>() as u32;
            if SetupDiGetDeviceInstallParamsW(set, &dev, &mut params) == 0 {
                return Err(last("Reading install settings"));
            }
            let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            let inf: Vec<u16> = format!("{windir}\\INF\\winusb.inf").encode_utf16().collect();
            params.DriverPath[..inf.len()].copy_from_slice(&inf);
            params.DriverPath[inf.len()] = 0;
            params.Flags |= DI_ENUMSINGLEINF;
            params.FlagsEx |= DI_FLAGSEX_ALLOWEXCLUDEDDRVS;
            if SetupDiSetDeviceInstallParamsW(set, &dev, &params) == 0 {
                return Err(last("Pointing Windows at winusb.inf"));
            }
            if SetupDiBuildDriverInfoList(set, &mut dev, SPDIT_CLASSDRIVER) == 0 {
                return Err(last("Listing drivers in winusb.inf"));
            }
            let mut drv: SP_DRVINFO_DATA_V2_W = zeroed();
            drv.cbSize = size_of::<SP_DRVINFO_DATA_V2_W>() as u32;
            if SetupDiEnumDriverInfoW(set, &dev, SPDIT_CLASSDRIVER, 0, &mut drv) == 0 {
                return Err(last("Finding the WinUSB driver"));
            }
            if SetupDiSetSelectedDriverW(set, &mut dev, &mut drv) == 0 {
                return Err(last("Selecting the WinUSB driver"));
            }
            let mut reboot = 0;
            if DiInstallDevice(null_mut(), set, &dev, &drv, 0, &mut reboot) == 0 {
                return Err(last("Installing the WinUSB driver"));
            }
            let name = wide("TI-84 Plus CE (RustyTI)");
            SetupDiSetDeviceRegistryPropertyW(set, &mut dev, SPDRP_FRIENDLYNAME, name.as_ptr() as *const u8, (name.len() * 2) as u32);
            Ok(reboot != 0)
        })();
        SetupDiDestroyDeviceInfoList(set);
        result
    }
}

/// Runs `RustyTI.exe --bind-driver <id>` elevated (one UAC prompt) and waits for it.
pub fn bind_elevated(instance_id: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (exe, verb, args) = (wide(&exe.to_string_lossy()), wide("runas"), wide(&format!("--bind-driver \"{instance_id}\"")));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(if GetLastError() == ERROR_CANCELLED { "Driver setup was cancelled".into() } else { "Couldn't start driver setup".into() });
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        match code {
            0 | 3 => Ok(()),
            _ => Err(format!("Driver setup failed (code {code}). See Diagnostics for details.")),
        }
    }
}

/// Entry point for the elevated `--bind-driver` run. Exit codes: 0 ok, 3 ok but restart needed.
pub fn bind_cli(instance_id: &str) -> i32 {
    let log = crate::data_dir().join("driver.log");
    let (code, msg) = match bind_winusb(instance_id) {
        Ok(false) => (0, "WinUSB installed".to_string()),
        Ok(true) => (3, "WinUSB installed, Windows wants a restart".to_string()),
        Err(e) => (1, e),
    };
    let _ = std::fs::create_dir_all(crate::data_dir());
    let _ = std::fs::write(log, format!("{instance_id}: {msg}\n"));
    code
}
