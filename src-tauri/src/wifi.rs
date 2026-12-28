use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct WifiInfo {
    pub index: u32,
    pub ssid: String,
    pub signal: u32,
    pub channel: Option<u32>,
    pub receive_kbps: u32,
    pub transmit_kbps: u32,
    pub phy: u32,
    pub authentication: u32,
    pub encrypted: bool,
}
#[cfg(windows)]
pub fn read() -> Result<Vec<WifiInfo>, String> {
    use std::{ffi::c_void, ptr, slice};
    use windows_sys::Win32::{
        Foundation::HANDLE,
        NetworkManagement::{
            IpHelper::{ConvertInterfaceGuidToLuid, ConvertInterfaceLuidToIndex},
            Ndis::NET_LUID_LH,
            WiFi::{
                wlan_intf_opcode_channel_number, wlan_intf_opcode_current_connection,
                WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle,
                WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO,
                WLAN_INTERFACE_INFO_LIST,
            },
        },
    };
    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WlanCloseHandle(self.0, ptr::null());
            }
        }
    }
    struct Memory(*mut c_void);
    impl Drop for Memory {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WlanFreeMemory(self.0);
                }
            }
        }
    }
    unsafe {
        let mut h = ptr::null_mut();
        let mut version = 0;
        if WlanOpenHandle(2, ptr::null(), &mut version, &mut h) != 0 {
            return Err("Windows WLAN service is unavailable.".into());
        }
        let handle = Handle(h);
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = ptr::null_mut();
        if WlanEnumInterfaces(handle.0, ptr::null(), &mut list) != 0 || list.is_null() {
            return Err("Wireless interfaces are unavailable.".into());
        }
        let _list = Memory(list.cast());
        let interfaces = slice::from_raw_parts(
            ptr::addr_of!((*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>(),
            (*list).dwNumberOfItems as usize,
        );
        let mut result = Vec::new();
        for iface in interfaces {
            let mut size = 0;
            let mut data = ptr::null_mut();
            let status = WlanQueryInterface(
                handle.0,
                &iface.InterfaceGuid,
                wlan_intf_opcode_current_connection,
                ptr::null(),
                &mut size,
                &mut data,
                ptr::null_mut(),
            );
            if status == 5 {
                return Err(
                    "Windows denied WLAN access. Check Location and Wi-Fi privacy settings.".into(),
                );
            }
            if status != 0 || data.is_null() {
                continue;
            }
            let _data = Memory(data);
            if (size as usize) < std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                continue;
            }
            let a = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
            let assoc = &a.wlanAssociationAttributes;
            let mut luid: NET_LUID_LH = std::mem::zeroed();
            let mut index = 0;
            if ConvertInterfaceGuidToLuid(&iface.InterfaceGuid, &mut luid) != 0
                || ConvertInterfaceLuidToIndex(&luid, &mut index) != 0
            {
                continue;
            }
            let mut channel_size = 0;
            let mut channel_data = ptr::null_mut();
            let channel_status = WlanQueryInterface(
                handle.0,
                &iface.InterfaceGuid,
                wlan_intf_opcode_channel_number,
                ptr::null(),
                &mut channel_size,
                &mut channel_data,
                ptr::null_mut(),
            );
            let channel = if channel_status == 0 && !channel_data.is_null() && channel_size >= 4 {
                let n = *(channel_data as *const u32);
                WlanFreeMemory(channel_data);
                Some(n)
            } else {
                if !channel_data.is_null() {
                    WlanFreeMemory(channel_data);
                }
                None
            };
            let n = (assoc.dot11Ssid.uSSIDLength as usize).min(32);
            result.push(WifiInfo {
                index,
                ssid: String::from_utf8_lossy(&assoc.dot11Ssid.ucSSID[..n]).into_owned(),
                signal: assoc.wlanSignalQuality,
                channel,
                receive_kbps: assoc.ulRxRate,
                transmit_kbps: assoc.ulTxRate,
                phy: assoc.dot11PhyType as u32,
                authentication: a.wlanSecurityAttributes.dot11AuthAlgorithm as u32,
                encrypted: a.wlanSecurityAttributes.bSecurityEnabled != 0,
            });
        }
        Ok(result)
    }
}
#[cfg(not(windows))]
pub fn read() -> Result<Vec<WifiInfo>, String> {
    Err("Windows WLAN is unavailable.".into())
}

#[tauri::command]
pub async fn wifi_status() -> Result<Vec<WifiInfo>, String> {
    tauri::async_runtime::spawn_blocking(read)
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct Network {
    ssid: String,
    frequency_mhz: f64,
    band: String,
    channel: Option<u32>,
    signal: u32,
    rssi_dbm: i32,
}
fn channel(mhz: u32) -> (String, Option<u32>) {
    match mhz {
        2484 => ("2.4 GHz".into(), Some(14)),
        2412..=2472 if (mhz - 2407).is_multiple_of(5) => ("2.4 GHz".into(), Some((mhz - 2407) / 5)),
        5000..=5895 if (mhz - 5000).is_multiple_of(5) => ("5 GHz".into(), Some((mhz - 5000) / 5)),
        5935 => ("6 GHz".into(), Some(2)),
        5955..=7115 if (mhz - 5950).is_multiple_of(5) => ("6 GHz".into(), Some((mhz - 5950) / 5)),
        _ => ("Unknown".into(), None),
    }
}
#[cfg(windows)]
fn survey() -> Result<Vec<Network>, String> {
    use std::{ptr, slice};
    use windows_sys::Win32::NetworkManagement::WiFi::*;
    unsafe {
        let mut h = ptr::null_mut();
        let mut version = 0;
        if WlanOpenHandle(2, ptr::null(), &mut version, &mut h) != 0 {
            return Err("WLAN service unavailable.".into());
        }
        let result = (|| {
            let mut list = ptr::null_mut();
            if WlanEnumInterfaces(h, ptr::null(), &mut list) != 0 || list.is_null() {
                return Err("No wireless interfaces available.".into());
            }
            let interfaces = slice::from_raw_parts(
                ptr::addr_of!((*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>(),
                (*list).dwNumberOfItems as usize,
            );
            let guids: Vec<_> = interfaces.iter().map(|i| i.InterfaceGuid).collect();
            WlanFreeMemory(list.cast());
            let mut accepted = Vec::new();
            for guid in guids {
                if WlanScan(h, &guid, ptr::null(), ptr::null(), ptr::null()) == 0 {
                    accepted.push(guid);
                }
            }
            if accepted.is_empty() {
                return Err("Windows denied or could not start the wireless survey. Check location permissions.".into());
            }
            std::thread::sleep(std::time::Duration::from_secs(4));
            let mut out = Vec::new();
            for guid in accepted {
                let mut bss: *mut WLAN_BSS_LIST = ptr::null_mut();
                if WlanGetNetworkBssList(
                    h,
                    &guid,
                    ptr::null(),
                    dot11_BSS_type_any,
                    0,
                    ptr::null(),
                    &mut bss,
                ) != 0
                    || bss.is_null()
                {
                    continue;
                }
                let entries = slice::from_raw_parts(
                    ptr::addr_of!((*bss).wlanBssEntries).cast::<WLAN_BSS_ENTRY>(),
                    (*bss).dwNumberOfItems as usize,
                );
                for e in entries {
                    let mhz = e.ulChCenterFrequency / 1000;
                    let (band, channel) = channel(mhz);
                    let n = (e.dot11Ssid.uSSIDLength as usize).min(32);
                    out.push(Network {
                        ssid: String::from_utf8_lossy(&e.dot11Ssid.ucSSID[..n]).into_owned(),
                        frequency_mhz: mhz as f64,
                        band,
                        channel,
                        signal: e.uLinkQuality,
                        rssi_dbm: e.lRssi,
                    });
                }
                WlanFreeMemory(bss.cast());
            }
            out.sort_by_key(|n| std::cmp::Reverse(n.signal));
            Ok(out)
        })();
        WlanCloseHandle(h, ptr::null());
        result
    }
}
#[cfg(not(windows))]
fn survey() -> Result<Vec<Network>, String> {
    Err("Windows WLAN is unavailable.".into())
}
#[tauri::command]
pub async fn wifi_survey() -> Result<Vec<Network>, String> {
    tauri::async_runtime::spawn_blocking(survey)
        .await
        .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channel_mapping() {
        assert_eq!(channel(2412).1, Some(1));
        assert_eq!(channel(2484).1, Some(14));
        assert_eq!(channel(5180).1, Some(36));
        assert_eq!(channel(5955).1, Some(1));
        assert_eq!(channel(3000).1, None);
    }
}
