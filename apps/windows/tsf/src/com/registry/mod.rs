//! 自注册：写 COM 的 InprocServer32，经 `ITfInputProcessorProfileMgr` / `ITfCategoryMgr` 把风铃登记成键盘类文本服务，
//! 并通过 `input.dll!InstallLayoutOrTip` 同步到当前用户的输入法列表（Windows「高级键盘设置 → 替代默认输入法」可见）。
//! 写的是 `HKEY_CLASSES_ROOT`，所以 regsvr32 要管理员。输入法图标文件在 [`icon`]。

mod icon;

use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_COMLESS, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT, GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIPCAP_UIELEMENTENABLED, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, ITfInputProcessorProfiles,
};
use windows::core::{BOOL, GUID, Interface, PCWSTR, Result, s, w};
use windows_registry::CLASSES_ROOT;

use crate::com::{
    CLSID_FENGLING, CLSID_FENGLING_STR, GUID_PROFILE, LANGID_ZH_CN, SERVICE_DESCRIPTION,
};

/// `InstallLayoutOrTip` 识别的 TIP 布局串：`LANGID:{CLSID}{GUID_PROFILE}`。
const TIP_LAYOUT: PCWSTR =
    w!("0804:{C50BA035-A5A3-4E19-BFC6-92A18DC1B1A9}{CAFD5AE9-E12A-4BB0-B742-63CC545656F3}");

/// `InstallLayoutOrTip` 卸载标志：从当前用户的输入法列表中移除该 TIP。
const ILOT_UNINSTALL: u32 = 0x0000_0001;

/// 除「键盘类 TIP」外还要声明沉浸式 / 系统托盘等能力，否则 Win10/11 的输入切换器会把它过滤掉（表现为「装上又消失」）。
const CATEGORIES: &[GUID] = &[
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_COMLESS,
    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
];

fn clsid_key() -> String {
    format!("CLSID\\{CLSID_FENGLING_STR}")
}

pub(crate) fn register() -> Result<()> {
    let module = crate::com::module_path()?;
    let base = CLASSES_ROOT.create(clsid_key())?;
    base.set_string("", SERVICE_DESCRIPTION)?;
    let inproc = base.create("InprocServer32")?;
    inproc.set_string("", module.to_string())?;
    inproc.set_string("ThreadingModel", "Apartment")?;
    register_profile()
}

/// 撤销 [`register`]，尽力而为。
pub(crate) fn unregister() -> Result<()> {
    let _ = unregister_profile();
    icon::uninstall();
    let _ = CLASSES_ROOT.remove_tree(clsid_key());
    Ok(())
}

fn register_profile() -> Result<()> {
    com_scope(|| {
        let profiles: ITfInputProcessorProfiles = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?
        };
        let profile_mgr: ITfInputProcessorProfileMgr = profiles.cast()?;
        // 末尾保留 0 终止符、传 slice 时不含 0，既满足 length-prefixed API，也防止系统内部按 null 扫描越界。
        let description = wide_z(SERVICE_DESCRIPTION);
        let desc_len = description.len().saturating_sub(1);
        let icon = icon::install()
            .map(|path| wide_z(&path.to_string_lossy()))
            .unwrap_or_else(|| vec![0]);
        let icon_len = icon.len().saturating_sub(1);
        unsafe {
            profiles.Register(&CLSID_FENGLING)?;
            profile_mgr.RegisterProfile(
                &CLSID_FENGLING,
                LANGID_ZH_CN,
                &GUID_PROFILE,
                &description[..desc_len],
                &icon[..icon_len],
                0,
                HKL::default(),
                0,
                true,
                0,
            )?;
        }
        let category: ITfCategoryMgr =
            unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)? };
        for catid in CATEGORIES {
            unsafe { category.RegisterCategory(&CLSID_FENGLING, catid, &CLSID_FENGLING)? };
        }
        let _ = install_layout_or_tip(true);
        Ok(())
    })
}

fn unregister_profile() -> Result<()> {
    let _ = install_layout_or_tip(false);
    com_scope(|| {
        if let Ok(category) = unsafe {
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        } {
            for catid in CATEGORIES {
                let _ =
                    unsafe { category.UnregisterCategory(&CLSID_FENGLING, catid, &CLSID_FENGLING) };
            }
        }
        if let Ok(profiles) = unsafe {
            CoCreateInstance::<_, ITfInputProcessorProfiles>(
                &CLSID_TF_InputProcessorProfiles,
                None,
                CLSCTX_INPROC_SERVER,
            )
        } {
            unsafe {
                if let Ok(profile_mgr) = profiles.cast::<ITfInputProcessorProfileMgr>() {
                    let _ = profile_mgr.UnregisterProfile(
                        &CLSID_FENGLING,
                        LANGID_ZH_CN,
                        &GUID_PROFILE,
                        0,
                    );
                } else {
                    let _ = profiles.RemoveLanguageProfile(
                        &CLSID_FENGLING,
                        LANGID_ZH_CN,
                        &GUID_PROFILE,
                    );
                }
                let _ = profiles.Unregister(&CLSID_FENGLING);
            }
        }
        Ok(())
    })
}

/// 调用 `input.dll!InstallLayoutOrTip` 将风铃登记到（或移出）当前用户的输入法列表，使其出现在系统设置与「替代默认输入法」中。
fn install_layout_or_tip(enable: bool) -> bool {
    type FnInstallLayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
    // SAFETY: `input.dll` 为 Windows 系统组件，签名按文档 `BOOL WINAPI InstallLayoutOrTip(LPCWSTR, DWORD)`。
    unsafe {
        let Ok(module) = LoadLibraryW(w!("input.dll")) else {
            return false;
        };
        let ok = GetProcAddress(module, s!("InstallLayoutOrTip")).is_some_and(|proc| {
            let func: FnInstallLayoutOrTip = core::mem::transmute(proc);
            let flags = if enable { 0 } else { ILOT_UNINSTALL };
            func(TIP_LAYOUT, flags).as_bool()
        });
        let _ = FreeLibrary(module);
        ok
    }
}

/// regsvr32 一般已初始化过 COM；已是别的套间模式（`RPC_E_CHANGED_MODE`）就不配对反初始化。
fn com_scope<T>(body: impl FnOnce() -> Result<T>) -> Result<T> {
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = body();
    if initialized {
        unsafe { CoUninitialize() };
    }
    result
}

/// 以 0 结尾的宽字符串。
fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
